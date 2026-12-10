use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::json;
use vityo_agent_host::{AcpClientCapabilities, AcpRuntime, AgentProcessLaunch};
use vityo_runtime::{ManagedPtyRegistry, PtyLaunch};
use vityo_runtime_config::runtime_config;

use crate::{CoreError, workspace::WorkspaceManager};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentLinkMode {
    Unconfigured,
    Ready,
    Demo,
    Connecting,
    Live,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentRole {
    User,
    Agent,
    Receipt,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMessage {
    pub id: String,
    pub role: AgentRole,
    pub text: String,
    pub demo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPermission {
    pub request_id: String,
    pub title: String,
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingProposal {
    pub review_id: String,
    pub summary: String,
    pub file_path: String,
    pub expected_revision: u64,
    pub new_content: String,
    pub diff_preview: String,
    pub operation_id: Option<String>,
    pub base_workspace_revision: Option<u64>,
}

struct TerminalState {
    stream_id: u32,
    output: String,
    truncated: bool,
    output_limit: usize,
}

pub fn discover_coding_agent_binary() -> Option<PathBuf> {
    let binary = if cfg!(windows) {
        "vityo-coding-agent.exe"
    } else {
        "vityo-coding-agent"
    };
    if let Ok(executable) = std::env::current_exe() {
        if cfg!(target_os = "macos") {
            if let Some(helper) = executable
                .parent()
                .and_then(|macos| macos.parent())
                .map(|contents| contents.join("Helpers").join(binary))
                .filter(|path| path.is_file())
            {
                return Some(helper);
            }
        } else if let Some(helper) = executable
            .parent()
            .map(|root| root.join("components").join(binary))
            .filter(|path| path.is_file())
        {
            return Some(helper);
        }
    }
    if let Some(path) = std::env::var_os("VITYO_CODING_AGENT_BIN")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }
    if let Ok(executable) = std::env::current_exe() {
        for ancestor in executable.ancestors() {
            for profile in ["release", "debug"] {
                let candidate = ancestor
                    .join("products")
                    .join("vityo_coding_agent")
                    .join("target")
                    .join(profile)
                    .join(binary);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub struct AgentBridge {
    runtime: AcpRuntime,
    ptys: ManagedPtyRegistry,
    mode: AgentLinkMode,
    messages: Vec<AgentMessage>,
    permissions: Vec<PendingPermission>,
    proposals: Vec<PendingProposal>,
    agent_id: Option<String>,
    session_id: Option<String>,
    terminal_states: HashMap<String, TerminalState>,
    next_message: u64,
}

impl Default for AgentBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentBridge {
    pub fn new() -> Self {
        let _operation = vityo_runtime_config::Operation::begin();
        Self {
            runtime: AcpRuntime::default(),
            ptys: ManagedPtyRegistry::configured(|c| {
                (
                    c.ide.agent_host.maximum_terminal_sessions,
                    c.ide.agent_host.maximum_terminal_output_bytes,
                )
            }),
            mode: AgentLinkMode::Unconfigured,
            messages: Vec::new(),
            permissions: Vec::new(),
            proposals: Vec::new(),
            agent_id: None,
            session_id: None,
            terminal_states: HashMap::new(),
            next_message: 1,
        }
    }

    pub fn mode(&self) -> &AgentLinkMode {
        &self.mode
    }

    pub fn messages(&self) -> &[AgentMessage] {
        &self.messages
    }

    pub fn permissions(&self) -> &[PendingPermission] {
        &self.permissions
    }

    pub fn proposals(&self) -> &[PendingProposal] {
        &self.proposals
    }

    pub fn connect(
        &mut self,
        provider_config: &Path,
        session_dir: &Path,
        workspace_root: &Path,
    ) -> Result<(), CoreError> {
        let _operation = vityo_runtime_config::Operation::begin();
        if !provider_config.is_file() {
            self.mode = AgentLinkMode::Unconfigured;
            self.push(AgentRole::System, "agent provider is not configured", false);
            return Err(CoreError::InvalidConfig(
                "provider configuration is required",
            ));
        }
        let raw = fs::read_to_string(provider_config)?;
        let value: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|_| CoreError::InvalidConfig("provider configuration is invalid"))?;
        if value.get("adapter").and_then(|v| v.as_str()) != Some("openai_compatible_chat")
            || value.get("endpointBase").and_then(|v| v.as_str()).is_none()
            || value.get("model").and_then(|v| v.as_str()).is_none()
        {
            self.mode = AgentLinkMode::Unconfigured;
            return Err(CoreError::InvalidConfig(
                "provider configuration is invalid",
            ));
        }
        let Some(binary) = discover_coding_agent_binary() else {
            self.mode = AgentLinkMode::Demo;
            self.push(
                AgentRole::System,
                "coding agent binary is unavailable; demo mode only",
                true,
            );
            return Err(CoreError::AgentUnavailable);
        };
        fs::create_dir_all(session_dir)?;
        self.mode = AgentLinkMode::Connecting;
        let launch = AgentProcessLaunch {
            runtime_config_path: vityo_runtime_config::runtime_config_service()
                .path()
                .map(Path::to_path_buf),
            agent_id: "vityo-coding-agent".to_owned(),
            executable: binary,
            arguments: vec![
                "--stdio-agent".into(),
                "--provider-config".into(),
                provider_config
                    .to_path_buf()
                    .into_os_string()
                    .into_string()
                    .map_err(|_| CoreError::InvalidConfig("provider path is not UTF-8"))?,
                "--session-dir".into(),
                session_dir
                    .to_path_buf()
                    .into_os_string()
                    .into_string()
                    .map_err(|_| CoreError::InvalidConfig("session path is not UTF-8"))?,
            ],
            working_directory: workspace_root.to_path_buf(),
        };
        let connection = self.runtime.connect(
            launch,
            ["_vityo.dev/workspace-change-proposal".to_owned()],
            AcpClientCapabilities {
                read_text_file: true,
                write_text_file: true,
                terminal: true,
            },
            runtime_config().ide.agent_host.maximum_message_bytes,
            None,
        );
        match connection {
            Ok(connection) => {
                let workspace = workspace_root.to_string_lossy().to_string();
                let session = self
                    .runtime
                    .new_session(&connection.agent_id, &workspace, None)
                    .map_err(|error| CoreError::Agent(format!("ACP session failed: {error:?}")))?;
                self.agent_id = Some(connection.agent_id);
                self.session_id = Some(session.session_id);
                self.mode = AgentLinkMode::Live;
                self.push(AgentRole::System, "coding agent connected", false);
                Ok(())
            }
            Err(error) => {
                self.mode = AgentLinkMode::Failed(format!("{error:?}"));
                Err(CoreError::Agent(format!(
                    "ACP connection failed: {error:?}"
                )))
            }
        }
    }

    pub fn start_prompt(&mut self, text: &str) -> Result<(), CoreError> {
        let session = self.session_id.clone().ok_or(CoreError::AgentUnavailable)?;
        self.runtime
            .start_prompt(&session, text)
            .map_err(|error| CoreError::Agent(format!("{error:?}")))?;
        self.push(AgentRole::User, text, false);
        Ok(())
    }

    pub fn cancel_prompt(&mut self) -> Result<bool, CoreError> {
        let session = self.session_id.clone().ok_or(CoreError::AgentUnavailable)?;
        self.runtime
            .cancel_prompt(&session)
            .map_err(|error| CoreError::Agent(format!("{error:?}")))
    }

    pub fn terminal_stream_ids(&self) -> Vec<String> {
        self.ptys.active_ids()
    }

    pub fn poll(&mut self, workspace: &mut WorkspaceManager) -> Result<(), CoreError> {
        let _operation = vityo_runtime_config::Operation::begin();
        let session = self.session_id.clone().ok_or(CoreError::AgentUnavailable)?;
        let result = self
            .runtime
            .poll(&session, 0)
            .map_err(|error| CoreError::Agent(format!("{error:?}")))?;
        for event in result.events {
            let role = if event.kind.contains("receipt") {
                AgentRole::Receipt
            } else {
                AgentRole::Agent
            };
            if let Some(text) = event.text {
                self.push(role, &text, false);
            }
        }
        for permission in result.permissions {
            self.permissions.push(PendingPermission {
                request_id: permission.permission_id,
                title: permission
                    .tool_call_title
                    .unwrap_or_else(|| "permission requested".to_owned()),
                options: permission
                    .options
                    .into_iter()
                    .map(|option| (option.option_id, option.name))
                    .collect(),
            });
        }
        for operation in result.client_operations {
            if let Some(response) = self.handle_client_operation(
                workspace,
                &operation.method,
                &operation.params,
                &operation.operation_id,
            ) {
                let _ = self.runtime.respond_client_operation(
                    &session,
                    &operation.operation_id,
                    response,
                );
            }
        }
        if let Some(exit) = result.process_exit_code {
            self.mode = AgentLinkMode::Failed(format!("agent exited with {exit}"));
        }
        Ok(())
    }

    fn handle_client_operation(
        &mut self,
        workspace: &mut WorkspaceManager,
        method: &str,
        params: &serde_json::Value,
        operation_id: &str,
    ) -> Option<serde_json::Value> {
        match method {
            "_vityo.dev/workspace-change-proposal" => {
                self.queue_proposal_from_params(params, workspace, operation_id)
            }
            "fs/read_text_file" => Some(self.read_text_operation(workspace, params)),
            "fs/write_text_file" => Some(self.write_text_operation(workspace, params)),
            "terminal/create" => Some(self.terminal_create_operation(params)),
            "terminal/output" => Some(self.terminal_output_operation(params)),
            "terminal/wait_for_exit" => Some(self.terminal_wait_operation(params)),
            "terminal/kill" => Some(self.terminal_kill_operation(params)),
            "terminal/release" => Some(self.terminal_release_operation(params)),
            _ => Some(json!({
                "errorCode": "unsupported_operation",
                "message": "operation is unsupported"
            })),
        }
    }

    fn read_text_operation(
        &mut self,
        workspace: &mut WorkspaceManager,
        params: &serde_json::Value,
    ) -> serde_json::Value {
        let Some(path) = params.get("path").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"path is required"});
        };
        let relative = match workspace_relative_path(workspace, path) {
            Ok(relative) => relative,
            Err(message) => return json!({"errorCode":"invalid_params","message":message}),
        };
        match workspace.open_file(&relative) {
            Ok(buffer) => {
                let line = params.get("line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
                let limit = params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as usize);
                let content = line_slice(&buffer.content, line, limit);
                let resource = slash_path(&relative);
                let snapshot =
                    workspace_snapshot(workspace, &resource, true, Some(buffer.revision));
                json!({
                    "content": content,
                    "_meta": {"vityo.dev": {"workspaceSnapshot": snapshot}}
                })
            }
            Err(_) => {
                let resource = slash_path(&relative);
                let exists = workspace
                    .root()
                    .is_some_and(|root| root.join(&relative).is_file());
                if exists {
                    json!({"errorCode":"io_error","message":"workspace file read failed"})
                } else {
                    let snapshot = workspace_snapshot(workspace, &resource, false, None);
                    json!({
                        "errorCode":"document_missing",
                        "message":"workspace document is missing",
                        "data": {"_meta": {"vityo.dev": {"workspaceSnapshot": snapshot}}}
                    })
                }
            }
        }
    }

    fn write_text_operation(
        &mut self,
        workspace: &mut WorkspaceManager,
        params: &serde_json::Value,
    ) -> serde_json::Value {
        let Some(path) = params.get("path").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"path is required"});
        };
        let Some(content) = params.get("content").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"content is required"});
        };
        let relative = match workspace_relative_path(workspace, path) {
            Ok(relative) => relative,
            Err(message) => return json!({"errorCode":"invalid_params","message":message}),
        };
        let resource = slash_path(&relative);
        let expected = workspace
            .actor()
            .read(&resource)
            .map(|(_, revision)| revision)
            .unwrap_or(0);
        match workspace.save_document(&relative, content, expected) {
            Ok(revision) => {
                let snapshot = workspace_snapshot(workspace, &resource, true, Some(revision));
                json!({"_meta": {"vityo.dev": {"workspaceSnapshot": snapshot}}})
            }
            Err(_) => json!({
                "errorCode":"document_revision_conflict",
                "message":"workspace document write conflicted"
            }),
        }
    }

    fn terminal_create_operation(&mut self, params: &serde_json::Value) -> serde_json::Value {
        let _operation = vityo_runtime_config::Operation::begin();
        let settings = runtime_config();
        let Some(command) = params.get("command").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"command is required"});
        };
        let arguments = params
            .get("args")
            .and_then(|v| v.as_array())
            .map(|args| {
                args.iter()
                    .filter_map(|arg| arg.as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut environment = HashMap::new();
        if let Some(env) = params.get("env").and_then(|v| v.as_array()) {
            for entry in env {
                if let (Some(name), Some(value)) = (
                    entry.get("name").and_then(|v| v.as_str()),
                    entry.get("value").and_then(|v| v.as_str()),
                ) {
                    environment.insert(name.to_owned(), value.to_owned());
                }
            }
        }
        let working_directory = params
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(PathBuf::from);
        if working_directory
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
        {
            return json!({"errorCode":"invalid_params","message":"cwd must be absolute"});
        }
        let output_limit = params
            .get("outputByteLimit")
            .and_then(|v| v.as_u64())
            .unwrap_or(settings.ide.agent_host.default_terminal_output_limit_bytes as u64)
            .clamp(
                1,
                settings.ide.agent_host.maximum_terminal_output_limit_bytes as u64,
            ) as usize;
        let terminal_id = format!("terminal-{}", uuid::Uuid::new_v4());
        match self.ptys.start(PtyLaunch {
            id: terminal_id.clone(),
            executable: command.to_owned(),
            arguments,
            working_directory,
            environment,
            rows: settings.ide.agent_host.terminal_default_rows,
            cols: settings.ide.agent_host.terminal_default_cols,
        }) {
            Ok(stream_id) => {
                self.terminal_states.insert(
                    terminal_id.clone(),
                    TerminalState {
                        stream_id,
                        output: String::new(),
                        truncated: false,
                        output_limit,
                    },
                );
                json!({"terminalId": terminal_id})
            }
            Err(_) => {
                json!({"errorCode":"terminal_start_failed","message":"terminal could not start"})
            }
        }
    }

    fn terminal_output_operation(&mut self, params: &serde_json::Value) -> serde_json::Value {
        let Some(terminal_id) = params.get("terminalId").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"terminalId is required"});
        };
        match self.drain_terminal(terminal_id) {
            Ok((output, truncated, exit_code)) => {
                let mut response = json!({"output": output, "truncated": truncated});
                if let Some(exit_code) = exit_code {
                    response["exitStatus"] = json!({"exitCode": exit_code});
                }
                response
            }
            Err(message) => json!({"errorCode":"unknown_terminal","message":message}),
        }
    }

    fn terminal_wait_operation(&mut self, params: &serde_json::Value) -> serde_json::Value {
        let _operation = vityo_runtime_config::Operation::begin();
        let settings = runtime_config();
        let Some(terminal_id) = params.get("terminalId").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"terminalId is required"});
        };
        loop {
            match self.drain_terminal(terminal_id) {
                Ok((_, _, Some(exit_code))) => return json!({"exitCode": exit_code}),
                Ok((_, _, None)) => std::thread::sleep(Duration::from_millis(
                    settings.ide.agent_host.terminal_wait_poll_interval_ms,
                )),
                Err(message) => {
                    return json!({"errorCode":"unknown_terminal","message":message});
                }
            }
        }
    }

    fn terminal_kill_operation(&mut self, params: &serde_json::Value) -> serde_json::Value {
        let Some(terminal_id) = params.get("terminalId").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"terminalId is required"});
        };
        let Some(stream_id) = self
            .terminal_states
            .get(terminal_id)
            .map(|state| state.stream_id)
        else {
            return json!({"errorCode":"unknown_terminal","message":"terminal is unknown"});
        };
        match self.ptys.kill(stream_id) {
            Ok(_) => json!({}),
            Err(_) => {
                json!({"errorCode":"terminal_kill_failed","message":"terminal could not be killed"})
            }
        }
    }

    fn terminal_release_operation(&mut self, params: &serde_json::Value) -> serde_json::Value {
        let Some(terminal_id) = params.get("terminalId").and_then(|v| v.as_str()) else {
            return json!({"errorCode":"invalid_params","message":"terminalId is required"});
        };
        let Some(state) = self.terminal_states.remove(terminal_id) else {
            return json!({"errorCode":"unknown_terminal","message":"terminal is unknown"});
        };
        match self.ptys.terminate(state.stream_id) {
            Ok(_) => json!({}),
            Err(_) => {
                json!({"errorCode":"terminal_release_failed","message":"terminal could not be released"})
            }
        }
    }

    fn drain_terminal(&mut self, terminal_id: &str) -> Result<(String, bool, Option<u32>), String> {
        let stream_id = self
            .terminal_states
            .get(terminal_id)
            .map(|state| state.stream_id)
            .ok_or_else(|| "terminal is unknown".to_owned())?;
        let chunk = self
            .ptys
            .drain(
                stream_id,
                runtime_config().ide.agent_host.terminal_drain_bytes,
            )
            .map_err(|_| "terminal output is unavailable".to_owned())?;
        let state = self
            .terminal_states
            .get_mut(terminal_id)
            .ok_or_else(|| "terminal is unknown".to_owned())?;
        state
            .output
            .push_str(&String::from_utf8_lossy(&chunk.payload));
        state.truncated |= chunk.truncated;
        if state.output.len() > state.output_limit {
            let excess = state.output.len() - state.output_limit;
            let mut boundary = excess.min(state.output.len());
            while !state.output.is_char_boundary(boundary) {
                boundary += 1;
            }
            state.output.drain(..boundary);
            state.truncated = true;
        }
        Ok((state.output.clone(), state.truncated, chunk.exit_code))
    }

    pub fn decide_permission(
        &mut self,
        request_id: &str,
        option_id: &str,
    ) -> Result<(), CoreError> {
        if !self.permissions.iter().any(|permission| {
            permission.request_id == request_id
                && permission.options.iter().any(|(id, _)| id == option_id)
        }) {
            return Err(CoreError::Validation(
                "permission option is not pending".into(),
            ));
        }
        self.runtime
            .resolve_permission(request_id, option_id)
            .map_err(|error| CoreError::Agent(format!("{error:?}")))?;
        self.permissions
            .retain(|permission| permission.request_id != request_id);
        Ok(())
    }

    pub fn apply_proposal(
        &mut self,
        review_id: &str,
        workspace: &mut WorkspaceManager,
    ) -> Result<(), CoreError> {
        let index = self
            .proposals
            .iter()
            .position(|proposal| proposal.review_id == review_id)
            .ok_or_else(|| CoreError::Validation("proposal is not pending".into()))?;
        let proposal = self.proposals[index].clone();
        if proposal
            .base_workspace_revision
            .is_some_and(|revision| revision != workspace.actor().revision())
        {
            self.proposals.remove(index);
            self.respond_proposal_operation(
                proposal.operation_id.as_deref(),
                proposal_response(
                    &proposal.review_id,
                    "conflict",
                    None,
                    None,
                    Some("workspace_revision_conflict"),
                ),
            );
            self.push(
                AgentRole::Receipt,
                &format!("proposal {review_id} conflicted with the workspace revision"),
                false,
            );
            return Err(CoreError::Validation(
                "proposal workspace revision conflicted".into(),
            ));
        }
        let revision = workspace.save_document(
            Path::new(&proposal.file_path),
            &proposal.new_content,
            proposal.expected_revision,
        );
        match revision {
            Ok(document_revision) => {
                let workspace_revision = workspace.actor().revision();
                self.proposals.remove(index);
                self.respond_proposal_operation(
                    proposal.operation_id.as_deref(),
                    proposal_response(
                        &proposal.review_id,
                        "committed",
                        Some(workspace_revision),
                        Some((&proposal.file_path, document_revision)),
                        None,
                    ),
                );
                self.push(
                    AgentRole::Receipt,
                    &format!("applied proposal {review_id}"),
                    false,
                );
                Ok(())
            }
            Err(error) => {
                self.proposals.remove(index);
                self.respond_proposal_operation(
                    proposal.operation_id.as_deref(),
                    proposal_response(
                        &proposal.review_id,
                        "conflict",
                        None,
                        None,
                        Some("document_revision_conflict"),
                    ),
                );
                Err(error)
            }
        }
    }

    pub fn reject_proposal(&mut self, review_id: &str) -> Result<(), CoreError> {
        let Some(index) = self
            .proposals
            .iter()
            .position(|proposal| proposal.review_id == review_id)
        else {
            return Err(CoreError::Validation("proposal is not pending".into()));
        };
        let proposal = self.proposals.remove(index);
        self.respond_proposal_operation(
            proposal.operation_id.as_deref(),
            proposal_response(&proposal.review_id, "rejected", None, None, None),
        );
        self.push(
            AgentRole::Receipt,
            &format!("rejected proposal {review_id}"),
            false,
        );
        Ok(())
    }

    pub fn queue_proposal(
        &mut self,
        review_id: impl Into<String>,
        summary: impl Into<String>,
        file_path: impl Into<String>,
        expected_revision: u64,
        old_content: &str,
        new_content: String,
    ) {
        let diff_preview = unified_diff_preview(old_content, &new_content, 3);
        self.proposals.push(PendingProposal {
            review_id: review_id.into(),
            summary: summary.into(),
            file_path: file_path.into(),
            expected_revision,
            new_content,
            diff_preview,
            operation_id: None,
            base_workspace_revision: None,
        });
    }

    fn queue_proposal_from_params(
        &mut self,
        params: &serde_json::Value,
        workspace: &mut WorkspaceManager,
        operation_id: &str,
    ) -> Option<serde_json::Value> {
        if self
            .proposals
            .iter()
            .any(|proposal| proposal.operation_id.as_deref() == Some(operation_id))
        {
            return None;
        }
        let proposal = params.get("proposal").unwrap_or(params);
        let review_id = proposal
            .get("id")
            .or_else(|| proposal.get("reviewId"))
            .and_then(|v| v.as_str())
            .unwrap_or("proposal")
            .to_owned();
        let base_workspace_revision = proposal
            .get("baseWorkspaceRevision")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| workspace.actor().revision());
        if base_workspace_revision != workspace.actor().revision() {
            return Some(proposal_response(
                &review_id,
                "conflict",
                None,
                None,
                Some("workspace_revision_conflict"),
            ));
        }
        let Some(resources) = proposal.get("resources").and_then(|v| v.as_array()) else {
            return Some(proposal_response(
                &review_id,
                "failed",
                None,
                None,
                Some("invalid_proposal"),
            ));
        };
        if resources.len() != 1 {
            return Some(proposal_response(
                &review_id,
                "failed",
                None,
                None,
                Some("unsupported_proposal_shape"),
            ));
        }
        let resource = &resources[0];
        let Some(file_path) = resource.get("resourceId").and_then(|v| v.as_str()) else {
            return Some(proposal_response(
                &review_id,
                "failed",
                None,
                None,
                Some("invalid_proposal"),
            ));
        };
        let expected_revision = resource
            .get("baseDocumentRevision")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let actual_revision = workspace
            .actor()
            .read(file_path)
            .map(|(_, revision)| revision);
        if actual_revision != Ok(expected_revision) {
            return Some(proposal_response(
                &review_id,
                "conflict",
                None,
                None,
                Some("document_revision_conflict"),
            ));
        }
        let buffer = match workspace.open_file(Path::new(file_path)) {
            Ok(buffer) => buffer,
            Err(_) => {
                return Some(proposal_response(
                    &review_id,
                    "conflict",
                    None,
                    None,
                    Some("document_missing"),
                ));
            }
        };
        let Some(edits) = resource.get("edits").and_then(|v| v.as_array()) else {
            return Some(proposal_response(
                &review_id,
                "failed",
                None,
                None,
                Some("invalid_proposal"),
            ));
        };
        let mut parsed_edits = Vec::with_capacity(edits.len());
        for edit in edits {
            let (Some(start), Some(end), Some(replacement)) = (
                edit.get("start").and_then(|v| v.as_u64()),
                edit.get("end").and_then(|v| v.as_u64()),
                edit.get("replacement").and_then(|v| v.as_str()),
            ) else {
                return Some(proposal_response(
                    &review_id,
                    "failed",
                    None,
                    None,
                    Some("invalid_proposal"),
                ));
            };
            if end < start {
                return Some(proposal_response(
                    &review_id,
                    "failed",
                    None,
                    None,
                    Some("invalid_edit_range"),
                ));
            }
            parsed_edits.push((start as usize, end as usize, replacement.to_owned()));
        }
        parsed_edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
        for pair in parsed_edits.windows(2) {
            if pair[1].1 > pair[0].0 {
                return Some(proposal_response(
                    &review_id,
                    "failed",
                    None,
                    None,
                    Some("overlapping_edits"),
                ));
            }
        }
        let mut new_content = buffer.content.clone();
        for (start, end, replacement) in parsed_edits {
            let (Some(start_byte), Some(end_byte)) = (
                utf16_position_to_byte(&new_content, start),
                utf16_position_to_byte(&new_content, end),
            ) else {
                return Some(proposal_response(
                    &review_id,
                    "failed",
                    None,
                    None,
                    Some("invalid_edit_range"),
                ));
            };
            new_content.replace_range(start_byte..end_byte, &replacement);
        }
        let summary = proposal
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("workspace change proposal")
            .to_owned();
        self.queue_proposal(
            review_id,
            summary,
            file_path,
            expected_revision,
            &buffer.content,
            new_content,
        );
        if let Some(pending) = self.proposals.last_mut() {
            pending.operation_id = Some(operation_id.to_owned());
            pending.base_workspace_revision = Some(base_workspace_revision);
        }
        None
    }

    fn respond_proposal_operation(
        &mut self,
        operation_id: Option<&str>,
        response: serde_json::Value,
    ) {
        if let (Some(session), Some(operation_id)) = (self.session_id.clone(), operation_id) {
            let _ = self
                .runtime
                .respond_client_operation(&session, operation_id, response);
        }
    }

    fn push(&mut self, role: AgentRole, text: &str, demo: bool) {
        let id = format!("message-{}", self.next_message);
        self.next_message += 1;
        let maximum_messages = runtime_config().ide.agent_host.maximum_agent_messages;
        if self.messages.len() >= maximum_messages {
            let overflow = self.messages.len() + 1 - maximum_messages;
            self.messages.drain(..overflow);
        }
        self.messages.push(AgentMessage {
            id,
            role,
            text: text.to_owned(),
            demo,
        });
    }
}

fn workspace_relative_path(workspace: &WorkspaceManager, value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if !path.is_absolute() {
        return Err("path must be absolute".to_owned());
    }
    let root = workspace
        .root()
        .ok_or_else(|| "workspace is not open".to_owned())?;
    if let Ok(relative) = path.strip_prefix(root)
        && !relative.as_os_str().is_empty()
    {
        return Ok(relative.to_path_buf());
    }
    if let Ok(canonical) = path.canonicalize()
        && let Ok(relative) = canonical.strip_prefix(root)
        && !relative.as_os_str().is_empty()
    {
        return Ok(relative.to_path_buf());
    }
    Err("path is outside the workspace".to_owned())
}

fn slash_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn line_slice(content: &str, line: usize, limit: Option<usize>) -> String {
    let start = line.saturating_sub(1);
    let lines = content.lines().skip(start);
    let selected = match limit {
        Some(limit) => lines.take(limit).collect::<Vec<_>>(),
        None => lines.collect::<Vec<_>>(),
    };
    let mut output = selected.join("\n");
    if !output.is_empty() && content.ends_with('\n') {
        output.push('\n');
    }
    output
}

fn workspace_snapshot(
    workspace: &WorkspaceManager,
    resource_id: &str,
    exists: bool,
    revision: Option<u64>,
) -> serde_json::Value {
    let mut snapshot = json!({
        "rootId": "flow-hero",
        "workspaceId": "workspace",
        "resourceId": resource_id,
        "workspaceRevision": workspace.actor().revision(),
        "documentExists": exists,
        "documentRevision": revision,
        "proposalEligible": false
    });
    if exists {
        snapshot["sourceRevision"] = json!(revision);
        snapshot["sourceKind"] = json!("workspace");
        snapshot["sourceDirty"] = json!(false);
        snapshot["proposalEligible"] = json!(true);
    }
    snapshot
}

fn utf16_position_to_byte(content: &str, position: usize) -> Option<usize> {
    if position == 0 {
        return Some(0);
    }
    let mut utf16 = 0usize;
    for (byte, ch) in content.char_indices() {
        if utf16 == position {
            return Some(byte);
        }
        utf16 += ch.len_utf16();
        if utf16 > position {
            return None;
        }
    }
    (utf16 == position).then_some(content.len())
}

fn proposal_response(
    proposal_id: &str,
    outcome: &str,
    workspace_revision: Option<u64>,
    document_revision: Option<(&str, u64)>,
    code: Option<&str>,
) -> serde_json::Value {
    let mut response = json!({
        "proposalId": proposal_id,
        "outcome": outcome
    });
    if let Some(workspace_revision) = workspace_revision {
        response["workspaceRevision"] = json!(workspace_revision);
    }
    if let Some((path, revision)) = document_revision {
        response["documentRevisions"] = json!({path: revision});
    }
    if let Some(code) = code {
        response["code"] = json!(code);
    }
    response
}

pub fn unified_diff_preview(old: &str, new: &str, context: usize) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut output = String::from("--- before\n+++ after\n");
    let max = old_lines.len().max(new_lines.len());
    let mut changed = Vec::new();
    for index in 0..max {
        if old_lines.get(index) != new_lines.get(index) {
            changed.push(index);
        }
    }
    if changed.is_empty() {
        output.push_str("@@ no changes @@\n");
        return output;
    }
    let first = changed
        .first()
        .copied()
        .unwrap_or(0)
        .saturating_sub(context);
    let last = (changed.last().copied().unwrap_or(0) + context + 1).min(max);
    output.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        first + 1,
        last - first,
        first + 1,
        last - first
    ));
    for index in first..last {
        match (old_lines.get(index), new_lines.get(index)) {
            (Some(old), Some(new)) if old == new => output.push_str(&format!(" {old}\n")),
            (Some(old), Some(new)) => {
                output.push_str(&format!("-{old}\n+{new}\n"));
            }
            (Some(old), None) => output.push_str(&format!("-{old}\n")),
            (None, Some(new)) => output.push_str(&format!("+{new}\n")),
            (None, None) => {}
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_guard_refuses_spawn_without_provider_config() {
        let root = std::env::temp_dir().join(format!("vityo-agent-guard-{}", uuid::Uuid::new_v4()));
        let mut bridge = AgentBridge::new();
        let result = bridge.connect(
            &root.join("missing-provider.json"),
            &root.join("sessions"),
            &root,
        );
        assert!(result.is_err());
        assert_eq!(bridge.mode(), &AgentLinkMode::Unconfigured);
    }

    #[test]
    fn permission_state_transition_rejects_unknown_option() {
        let mut bridge = AgentBridge::new();
        bridge.permissions.push(PendingPermission {
            request_id: "permission-1".into(),
            title: "write file".into(),
            options: vec![("allow".into(), "Allow".into())],
        });
        assert!(bridge.decide_permission("permission-1", "missing").is_err());
        assert_eq!(bridge.permissions().len(), 1);
    }

    #[test]
    fn proposal_diff_preview_and_reject_transition() {
        let diff = unified_diff_preview("one\ntwo\nthree\n", "one\nTWO\nthree\nfour\n", 1);
        assert!(diff.contains("-two"));
        assert!(diff.contains("+TWO"));
        assert!(diff.contains("+four"));
        let mut bridge = AgentBridge::new();
        bridge.queue_proposal(
            "review-1",
            "edit",
            "src/main.styio",
            0,
            "one\ntwo\n",
            "one\nTWO\n".into(),
        );
        assert_eq!(bridge.proposals().len(), 1);
        assert!(bridge.proposals()[0].diff_preview.contains("+TWO"));
        bridge.reject_proposal("review-1").unwrap();
        assert!(bridge.proposals().is_empty());
        assert!(
            bridge
                .messages()
                .iter()
                .any(|message| message.role == AgentRole::Receipt)
        );
    }

    #[test]
    fn proposal_params_apply_utf16_edits_and_queue_review() {
        let root = std::env::temp_dir().join(format!(
            "vityo-agent-proposal-parse-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("main.styio"), "alpha 😀 omega\n").unwrap();
        let mut workspace = WorkspaceManager::new();
        workspace.open_root(root.clone()).unwrap();
        let buffer = workspace.open_file(Path::new("main.styio")).unwrap();
        assert_eq!(buffer.revision, 0);
        let utf16_end = "alpha 😀".encode_utf16().count() as u64;
        let params = json!({
            "sessionId": "remote",
            "proposal": {
                "id": "proposal-utf16",
                "baseWorkspaceRevision": workspace.actor().revision(),
                "resources": [{
                    "resourceId": "main.styio",
                    "baseDocumentRevision": 0,
                    "edits": [{"start": 6, "end": utf16_end, "replacement": "snowman"}]
                }]
            }
        });
        let mut bridge = AgentBridge::new();
        assert!(
            bridge
                .queue_proposal_from_params(&params, &mut workspace, "operation-1")
                .is_none()
        );
        assert_eq!(bridge.proposals().len(), 1);
        assert_eq!(bridge.proposals()[0].new_content, "alpha snowman omega\n");
        assert_eq!(
            bridge.proposals()[0].operation_id.as_deref(),
            Some("operation-1")
        );
        assert!(
            bridge
                .queue_proposal_from_params(&params, &mut workspace, "operation-1")
                .is_none()
        );
        assert_eq!(bridge.proposals().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn proposal_revision_conflict_is_immediate_and_not_queued() {
        let root = std::env::temp_dir().join(format!(
            "vityo-agent-proposal-conflict-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("main.styio"), "alpha\n").unwrap();
        let mut workspace = WorkspaceManager::new();
        workspace.open_root(root).unwrap();
        let params = json!({
            "proposal": {
                "id": "stale",
                "baseWorkspaceRevision": 99,
                "resources": []
            }
        });
        let mut bridge = AgentBridge::new();
        let response = bridge
            .queue_proposal_from_params(&params, &mut workspace, "operation-stale")
            .unwrap();
        assert_eq!(response["outcome"], "conflict");
        assert!(bridge.proposals().is_empty());
    }

    #[test]
    fn terminal_lifecycle_operations_are_host_managed() {
        let mut bridge = AgentBridge::new();
        let (shell, script) = if cfg!(windows) {
            ("cmd.exe", "/C echo terminal-ready")
        } else {
            ("/bin/sh", "-c printf terminal-ready")
        };
        let args = if cfg!(windows) {
            vec![script]
        } else {
            vec!["-c", "printf terminal-ready"]
        };
        let created = bridge.terminal_create_operation(&json!({
            "command": shell,
            "args": args,
            "outputByteLimit": 4096
        }));
        let terminal_id = created["terminalId"].as_str().unwrap().to_owned();
        let waited = bridge.terminal_wait_operation(&json!({"terminalId": terminal_id}));
        assert_eq!(waited["exitCode"], 0);
        let output = bridge.terminal_output_operation(&json!({"terminalId": terminal_id}));
        assert!(
            output["output"]
                .as_str()
                .unwrap()
                .contains("terminal-ready")
        );
        let released = bridge.terminal_release_operation(&json!({"terminalId": terminal_id}));
        assert!(released.as_object().unwrap().is_empty());
    }

    #[test]
    fn apply_proposal_writes_through_workspace_revision() {
        let root =
            std::env::temp_dir().join(format!("vityo-agent-proposal-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.styio"), "old\n").unwrap();
        let mut workspace = WorkspaceManager::new();
        workspace.open_root(root.clone()).unwrap();
        let buffer = workspace.open_file(Path::new("src/main.styio")).unwrap();
        assert_eq!(buffer.revision, 0);
        let mut bridge = AgentBridge::new();
        bridge.queue_proposal(
            "review-apply",
            "edit",
            "src/main.styio",
            0,
            "old\n",
            "new\n".into(),
        );
        bridge
            .apply_proposal("review-apply", &mut workspace)
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("src/main.styio")).unwrap(),
            "new\n"
        );
        assert!(bridge.proposals().is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
