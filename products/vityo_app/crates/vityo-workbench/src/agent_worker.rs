use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender},
    },
    thread::{self, JoinHandle},
};

use serde_json::Value;
use vityo_core::{
    agent::{AgentLinkMode, AgentMessage, PendingPermission, PendingProposal},
    virtual_agent::{VaEvent, VaServeClient, locate_va_binary},
};

#[derive(Debug)]
pub enum AgentCommand {
    Connect {
        generation: u64,
        profile_id: String,
        patch: Option<Value>,
        cwd: PathBuf,
        model: Option<String>,
        effort: Option<String>,
    },
    Prompt {
        text: String,
        generation: u64,
    },
    Cancel,
    DecidePermission {
        request_id: String,
        option_id: String,
    },
    Disconnect,
    Shutdown,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentSnapshot {
    pub mode: Option<AgentLinkMode>,
    pub messages: Vec<AgentMessage>,
    pub permissions: Vec<PendingPermission>,
    pub proposals: Vec<PendingProposal>,
}

#[derive(Debug)]
pub enum AgentWorkerEvent {
    Snapshot(AgentSnapshot),
    Va {
        generation: u64,
        event: VaEvent,
    },
    TurnFinished {
        generation: u64,
        result: Result<Value, String>,
    },
    Error(String),
}

pub struct AgentWorkerHandle {
    pub commands: Sender<AgentCommand>,
    events: Arc<std::sync::Mutex<Receiver<AgentWorkerEvent>>>,
    thread: Option<JoinHandle<()>>,
}

impl AgentWorkerHandle {
    pub fn events_receiver(&self) -> Arc<std::sync::Mutex<Receiver<AgentWorkerEvent>>> {
        self.events.clone()
    }

    pub fn start() -> Self {
        let (command_tx, command_rx) = std::sync::mpsc::channel();
        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let thread = thread::spawn(move || worker_loop(command_rx, event_tx));
        Self {
            commands: command_tx,
            events: Arc::new(std::sync::Mutex::new(event_rx)),
            thread: Some(thread),
        }
    }
}

impl Drop for AgentWorkerHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(AgentCommand::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct ActiveVaSession {
    generation: u64,
    client: Arc<VaServeClient>,
    session_id: String,
    model: Option<String>,
    effort: Option<String>,
}

impl ActiveVaSession {
    fn close(&self) {
        let _ = self.client.close_session(&self.session_id);
    }
}

fn snapshot(mode: AgentLinkMode) -> AgentSnapshot {
    AgentSnapshot {
        mode: Some(mode),
        ..Default::default()
    }
}

fn worker_loop(commands: Receiver<AgentCommand>, events: Sender<AgentWorkerEvent>) {
    let mut active: Option<ActiveVaSession> = None;
    let prompt_running = Arc::new(AtomicBool::new(false));

    while let Ok(command) = commands.recv() {
        match command {
            AgentCommand::Connect {
                generation,
                profile_id,
                patch,
                cwd,
                model,
                effort,
            } => {
                if let Some(old) = active.take() {
                    old.close();
                }
                prompt_running.store(false, Ordering::SeqCst);
                let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                    AgentLinkMode::Connecting,
                )));
                let Some(va_bin) = locate_va_binary() else {
                    let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                        AgentLinkMode::Unconfigured,
                    )));
                    let _ = events.send(AgentWorkerEvent::Error(
                        "未找到 va；请先安装 Virtual-Agent".into(),
                    ));
                    continue;
                };
                let (va_events, va_rx) = std::sync::mpsc::channel();
                match VaServeClient::spawn(&va_bin, va_events) {
                    Ok(client) => match client.open_session(&profile_id, &cwd, patch) {
                        Ok(opened) => {
                            let session_id = opened
                                .get("sessionId")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            if session_id.is_empty() {
                                let _ = events.send(AgentWorkerEvent::Error(
                                    "va serve 未返回 sessionId".into(),
                                ));
                                let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                                    AgentLinkMode::Failed("missing sessionId".into()),
                                )));
                                continue;
                            }
                            active = Some(ActiveVaSession {
                                generation,
                                client,
                                session_id,
                                model,
                                effort,
                            });
                            let forward_events = events.clone();
                            thread::spawn(move || {
                                while let Ok(event) = va_rx.recv() {
                                    if forward_events
                                        .send(AgentWorkerEvent::Va { generation, event })
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                            });
                            let _ = events
                                .send(AgentWorkerEvent::Snapshot(snapshot(AgentLinkMode::Live)));
                        }
                        Err(error) => {
                            let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                                AgentLinkMode::Failed(error.to_string()),
                            )));
                            let _ = events.send(AgentWorkerEvent::Error(format!(
                                "va session/open 失败: {error}"
                            )));
                        }
                    },
                    Err(error) => {
                        let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                            AgentLinkMode::Failed(error.to_string()),
                        )));
                        let _ = events.send(AgentWorkerEvent::Error(format!(
                            "va serve 启动失败: {error}"
                        )));
                    }
                }
            }
            AgentCommand::Prompt { text, generation } => {
                let Some(session) = active.as_ref() else {
                    let message = "Agent 未连接".to_owned();
                    let _ = events.send(AgentWorkerEvent::Error(message.clone()));
                    let _ = events.send(AgentWorkerEvent::TurnFinished {
                        generation,
                        result: Err(message),
                    });
                    continue;
                };
                if prompt_running.load(Ordering::SeqCst) {
                    let _ = events.send(AgentWorkerEvent::Error("已有 Agent 请求正在进行".into()));
                    continue;
                }
                prompt_running.store(true, Ordering::SeqCst);
                let running = prompt_running.clone();
                let generation = session.generation;
                let client = session.client.clone();
                let session_id = session.session_id.clone();
                let model = session.model.clone();
                let effort = session.effort.clone();
                let prompt_events = events.clone();
                thread::spawn(move || {
                    let result = client
                        .prompt(&session_id, &text, model.as_deref(), effort.as_deref())
                        .map_err(|error| error.to_string());
                    running.store(false, Ordering::SeqCst);
                    let _ =
                        prompt_events.send(AgentWorkerEvent::TurnFinished { generation, result });
                });
            }
            AgentCommand::Cancel => {
                if let Some(session) = active.as_ref()
                    && let Err(error) = session.client.cancel(&session.session_id)
                {
                    let _ = events.send(AgentWorkerEvent::Error(format!("取消失败: {error}")));
                }
            }
            AgentCommand::DecidePermission {
                request_id,
                option_id,
            } => {
                if let Some(session) = active.as_ref() {
                    let rpc_id = serde_json::from_str::<Value>(&request_id)
                        .unwrap_or_else(|_| Value::String(request_id.clone()));
                    let selected = if option_id == "__cancel__" {
                        None
                    } else {
                        Some(option_id)
                    };
                    if let Err(error) = session.client.respond_permission(rpc_id, selected) {
                        let _ = events.send(AgentWorkerEvent::Error(format!(
                            "权限响应发送失败: {error}"
                        )));
                    }
                }
            }
            AgentCommand::Disconnect => {
                if let Some(old) = active.take() {
                    old.close();
                }
                prompt_running.store(false, Ordering::SeqCst);
                let _ = events.send(AgentWorkerEvent::Snapshot(snapshot(
                    AgentLinkMode::Unconfigured,
                )));
            }
            AgentCommand::Shutdown => {
                if let Some(old) = active.take() {
                    old.close();
                }
                break;
            }
        }
    }
}
