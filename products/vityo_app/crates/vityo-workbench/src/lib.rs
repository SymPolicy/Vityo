mod agent_worker;
mod palette;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use agent_worker::{AgentCommand, AgentWorkerEvent, AgentWorkerHandle};
use gpui::{
    AnyElement, Context, Entity, Focusable, KeyDownEvent, MouseButton, PathPromptOptions, Window,
    actions, div, prelude::*, px, relative,
};
use palette::{PaletteCommand, PaletteItem, filter_palette, move_selection};
use vityo_core::{
    agent::AgentLinkMode,
    config::{ConfigStore, ThemePref, ToolchainPref},
    flow::{Diagnostic, demo_styio_source, project_styio_flow},
    language::{LspClient, file_uri},
    toolchain::{
        ExecutionKind, ExecutionOutcome, ExecutionRouteStatus, ExecutionUnavailableCause,
        ToolchainKind, ToolchainProbeResult, discover_toolchain, run_pafio_command,
    },
    virtual_agent::{
        AgentSelection, VaLinkMode, VirtualAgentCatalog, load_agent_selection, save_agent_selection,
    },
    workspace::{DocumentBuffer, WorkspaceEntry, WorkspaceManager, is_styio_source},
};
use vityo_editor::{CodeEditor, EditorEvent, EditorTab};
use vityo_flow::{FlowBoard, FlowBoardEvent, RunStrip, RunStripEvent};
use vityo_runtime_config::runtime_config;
use vityo_theme::{FONT_MONO, FONT_SANS, RADIUS_MD, ThemeMode, VityoTheme};
use vityo_ui::{
    Button, ButtonVariant, Divider, EffortClick, EffortSlider, Icon, IconName, SectionHeader,
    SegmentedControl, StatusBadge, TextInput, TextInputEvent,
};

actions!(
    vityo_workbench,
    [
        QuickOpen,
        ToggleExplorer,
        ToggleSettings,
        ShowFlow,
        ShowCode,
        CloseOverlay,
        SaveDocument,
        ToggleTheme,
        OpenWorkspace,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Flow,
    Code,
}

#[derive(Debug)]
enum ExecutionEvent {
    Line(String),
    Done(ExecutionOutcome),
}

pub struct Workbench {
    mode: ViewMode,
    explorer_open: bool,
    settings_open: bool,
    agent_open: bool,
    agent_selector_open: bool,
    quick_open: bool,
    config: ConfigStore,
    workspace: WorkspaceManager,
    workspace_pref: vityo_core::config::WorkspacePref,
    open_buffers: Vec<DocumentBuffer>,
    active_buffer_index: usize,
    expanded_dirs: HashSet<PathBuf>,
    dir_entries: HashMap<PathBuf, Vec<WorkspaceEntry>>,
    dir_errors: HashMap<PathBuf, String>,
    editor: Entity<CodeEditor>,
    flow: Entity<FlowBoard>,
    run_strip: Entity<RunStrip>,
    quick_input: Entity<TextInput>,
    prompt_input: Entity<TextInput>,
    pafio_input: Entity<TextInput>,
    styio_input: Entity<TextInput>,
    lsp_input: Entity<TextInput>,
    quick_items: Vec<PaletteItem>,
    quick_file_cache: Vec<PathBuf>,
    quick_query: String,
    quick_selected: usize,
    output_lines: Vec<String>,
    diagnostics: Vec<Diagnostic>,
    saved_positions: HashMap<String, (f32, f32)>,
    execution_route: ExecutionRouteStatus,
    execution_cancel: Option<Arc<AtomicBool>>,
    execution_kind: Option<ExecutionKind>,
    toolchain_pref: ToolchainPref,
    toolchain_probes: Vec<ToolchainProbeResult>,
    probe_epoch: u64,
    lsp: Option<LspClient>,
    lsp_starting: bool,
    workspace_epoch: u64,
    lsp_status: String,
    agent: AgentWorkerHandle,
    agent_snapshot: agent_worker::AgentSnapshot,
    agent_connect_attempted: bool,
    agent_streaming: bool,
    agent_generation: u64,
    va_catalog: VirtualAgentCatalog,
    agent_selection: Option<AgentSelection>,
    va_refreshing: bool,
    va_status: String,
    lsp_version: u64,
    toolchain_status: String,
}

impl Workbench {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let config = ConfigStore::new(ConfigStore::default_user_dir());
        if let Ok(theme) = config.read_theme() {
            match theme {
                ThemePref::Dark => cx.global_mut::<VityoTheme>().set_mode(ThemeMode::Dark),
                ThemePref::Light => cx.global_mut::<VityoTheme>().set_mode(ThemeMode::Light),
            }
        }
        let mut workspace_pref = config.read_workspace().unwrap_or_default();
        if workspace_pref.attached_roots.is_empty()
            && let Some(root) = workspace_pref.root.clone()
        {
            workspace_pref.attached_roots.push(root);
        }
        let toolchain_pref = config.read_toolchain().unwrap_or_default();
        let saved_agent_selection = load_agent_selection(&config).unwrap_or_default();
        let demo = DocumentBuffer::demo("pipeline.styio", demo_styio_source());
        let mut graph = project_styio_flow(&demo.content, demo.revision, None, &HashMap::new());
        graph.demo = true;
        let diagnostics = graph.diagnostics.clone();
        let flow = cx.new(|_| FlowBoard::new(graph));
        let editor = cx.new(|cx| {
            let mut editor = CodeEditor::new(cx);
            editor.set_buffer(demo.clone(), cx);
            editor
        });
        let run_strip = cx.new(|_| RunStrip::new(ExecutionRouteStatus::Probing, false));
        flow.update(cx, |flow, cx| {
            flow.set_run_strip(Some(run_strip.clone()), cx)
        });
        let quick_input = cx.new(|cx| TextInput::new("搜索文件或命令", cx));
        let prompt_input = cx.new(|cx| TextInput::new("向 Agent 描述你的数据流…", cx));
        let pafio_input = cx.new(|cx| TextInput::new("pafio 路径", cx));
        let styio_input = cx.new(|cx| TextInput::new("styio 路径", cx));
        let lsp_input = cx.new(|cx| TextInput::new("styio_lspd 路径", cx));
        pafio_input.update(cx, |input, cx| {
            input.set_text_idle(
                toolchain_pref
                    .pafio_bin
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                cx,
            )
        });
        styio_input.update(cx, |input, cx| {
            input.set_text_idle(
                toolchain_pref
                    .styio_bin
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                cx,
            )
        });
        lsp_input.update(cx, |input, cx| {
            input.set_text_idle(
                toolchain_pref
                    .styio_lspd_bin
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                cx,
            )
        });

        cx.subscribe(&editor, |this, _editor, event, cx| match event {
            EditorEvent::Changed => this.editor_changed(cx),
            EditorEvent::SaveRequested => this.save_active(cx),
            EditorEvent::SelectTab(id) => this.select_tab(id, cx),
            EditorEvent::CloseTab(id) => this.close_tab(id, cx),
            EditorEvent::JumpToLine(_) => {}
        })
        .detach();
        cx.subscribe(&flow, |this, _flow, event, cx| match event {
            FlowBoardEvent::NodeMoved { id, pos } => {
                this.saved_positions.insert(id.clone(), *pos);
            }
            FlowBoardEvent::NodeSelected(id) => this.node_selected(id, cx),
            FlowBoardEvent::FlowControlRequested => {
                if this.execution_cancel.is_some() {
                    this.stop_execution(cx);
                } else if matches!(this.execution_route, ExecutionRouteStatus::Live { .. })
                    || this
                        .workspace
                        .root()
                        .is_some_and(|root| root.join("pafio.toml").is_file())
                {
                    this.start_execution(ExecutionKind::Run, cx);
                } else {
                    this.flow.update(cx, |flow, cx| flow.toggle_flowing(cx));
                }
            }
            FlowBoardEvent::JumpToSource(line) => {
                this.editor
                    .update(cx, |editor, cx| editor.jump_to_line(*line, cx));
                this.mode = ViewMode::Code;
            }
        })
        .detach();
        cx.subscribe(&run_strip, |this, _strip, event, cx| match event {
            RunStripEvent::RunRequested => this.start_execution(ExecutionKind::Run, cx),
            RunStripEvent::StopRequested => this.stop_execution(cx),
            RunStripEvent::ClearRequested => {
                this.output_lines.clear();
                cx.notify();
            }
            RunStripEvent::OpenToolchainSettings => {
                this.settings_open = true;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&prompt_input, |this, input, event, cx| {
            let TextInputEvent::Submitted(text) = event;
            this.send_agent_prompt(text.clone(), cx);
            input.update(cx, |input, cx| input.set_text_idle("", cx));
        })
        .detach();
        cx.subscribe(&quick_input, |this, _input, event, cx| {
            if matches!(event, TextInputEvent::Submitted(_)) {
                this.execute_quick_selection(cx);
            }
        })
        .detach();

        let agent = AgentWorkerHandle::start();
        let receiver = agent.events_receiver();
        cx.spawn(async move |this, cx| {
            loop {
                let receiver = receiver.clone();
                let event = cx
                    .background_executor()
                    .spawn(async move {
                        match receiver.lock() {
                            Ok(receiver) => receiver.recv().ok(),
                            Err(_) => None,
                        }
                    })
                    .await;
                let Some(event) = event else { break };
                if this
                    .update(cx, |this, cx| this.handle_agent_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let mut this = Self {
            mode: ViewMode::Flow,
            explorer_open: false,
            settings_open: false,
            agent_open: true,
            agent_selector_open: false,
            quick_open: false,
            config,
            workspace: WorkspaceManager::new(),
            workspace_pref: workspace_pref.clone(),
            open_buffers: vec![demo],
            active_buffer_index: 0,
            expanded_dirs: HashSet::new(),
            dir_entries: HashMap::new(),
            dir_errors: HashMap::new(),
            editor,
            flow,
            run_strip,
            quick_input,
            prompt_input,
            pafio_input,
            styio_input,
            lsp_input,
            quick_items: Vec::new(),
            quick_file_cache: Vec::new(),
            quick_query: String::new(),
            quick_selected: 0,
            output_lines: vec!["执行环境尚未运行".into()],
            diagnostics,
            saved_positions: HashMap::new(),
            execution_route: ExecutionRouteStatus::Probing,
            execution_cancel: None,
            execution_kind: None,
            toolchain_pref,
            toolchain_probes: Vec::new(),
            probe_epoch: 0,
            lsp: None,
            lsp_starting: false,
            workspace_epoch: 0,
            lsp_status: "未探测".into(),
            agent,
            agent_snapshot: Default::default(),
            agent_connect_attempted: false,
            agent_streaming: false,
            agent_generation: 0,
            va_catalog: VirtualAgentCatalog {
                va_bin: None,
                registry_path: None,
                agents: Vec::new(),
            },
            agent_selection: saved_agent_selection,
            va_refreshing: false,
            va_status: "尚未探测".into(),
            lsp_version: 1,
            toolchain_status: String::new(),
        };
        this.sync_tabs(cx);
        this.probe_toolchains(cx);
        this.refresh_virtual_agent_catalog(cx);
        let root = workspace_pref
            .root
            .or_else(|| std::env::var_os("VITYO_WORKSPACE").map(PathBuf::from));
        if let Some(root) = root.filter(|path| path.is_dir()) {
            this.open_workspace_async(root, false, cx);
        } else {
            this.refresh_projection(cx);
        }
        this
    }

    fn push_output_line(&mut self, line: impl Into<String>) {
        if self.output_lines.len() >= 2000 {
            self.output_lines
                .drain(..self.output_lines.len() + 1 - 2000);
        }
        self.output_lines.push(line.into());
    }

    fn push_execution_output_line(&mut self, line: impl Into<String>) {
        let line = line.into();
        self.push_output_line(line.clone());
        const EXECUTION_MESSAGE_ID: &str = "execution-live-output";
        if let Some(message) = self
            .agent_snapshot
            .messages
            .iter_mut()
            .find(|message| message.id == EXECUTION_MESSAGE_ID)
        {
            message.text.push('\n');
            message.text.push_str(&line);
            if message.text.len() > 6000 {
                let mut cut = message.text.len() - 6000;
                while !message.text.is_char_boundary(cut) {
                    cut += 1;
                }
                message.text.replace_range(..cut, "…\n");
            }
        } else {
            self.agent_snapshot
                .messages
                .push(vityo_core::agent::AgentMessage {
                    id: EXECUTION_MESSAGE_ID.into(),
                    role: vityo_core::agent::AgentRole::Receipt,
                    text: line,
                    demo: false,
                });
        }
    }

    fn active_buffer(&self) -> &DocumentBuffer {
        &self.open_buffers[self.active_buffer_index]
    }

    fn sync_editor_back(&mut self, cx: &Context<Self>) {
        let buffer = self.editor.read(cx).state.buffer.clone();
        if let Some(slot) = self.open_buffers.get_mut(self.active_buffer_index) {
            *slot = buffer;
        }
    }

    fn editor_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_editor_back(cx);
        self.lsp_version = self.lsp_version.saturating_add(1);
        let lsp_version = self.lsp_version;
        let lsp_change = self
            .workspace
            .root()
            .zip(self.active_buffer().relative_path.clone())
            .map(|(root, relative)| {
                let buffer = self.active_buffer();
                (
                    file_uri(&root.join(relative)),
                    lsp_version,
                    buffer.content.clone(),
                )
            });
        if let (Some(lsp), Some((uri, revision, content))) = (&mut self.lsp, lsp_change) {
            let _ = lsp.did_change(&uri, revision, &content);
        }
        self.refresh_projection(cx);
    }

    fn refresh_projection(&mut self, cx: &mut Context<Self>) {
        self.sync_editor_back(cx);
        let buffer = self.active_buffer().clone();
        let analysis_uri = self
            .workspace
            .root()
            .zip(buffer.relative_path.clone())
            .map(|(root, relative)| file_uri(&root.join(relative)));
        let analysis = self.lsp.as_mut().and_then(|lsp| {
            analysis_uri
                .as_deref()
                .map(|uri| lsp.analysis(uri, buffer.revision))
        });
        let symbols = analysis
            .as_ref()
            .and_then(|analysis| analysis.authoritative.then_some(analysis.symbols.clone()));
        let mut graph = project_styio_flow(
            &buffer.content,
            buffer.revision,
            symbols.as_deref(),
            &self.saved_positions,
        );
        graph.demo = buffer.demo;
        if self.execution_cancel.is_some() {
            for edge in &mut graph.edges {
                edge.hot = true;
            }
            for node in &mut graph.nodes {
                node.status = vityo_core::flow::NodeStatus::Running;
            }
        }
        if let Some(analysis) =
            analysis.filter(|analysis| analysis.authoritative && !analysis.diagnostics.is_empty())
        {
            graph.diagnostics.extend(analysis.diagnostics);
            graph
                .diagnostics
                .sort_by_key(|diagnostic| (diagnostic.line, diagnostic.column));
            graph
                .diagnostics
                .dedup_by(|left, right| left.line == right.line && left.message == right.message);
        }
        self.diagnostics = graph.diagnostics.clone();
        self.editor.update(cx, |editor, cx| {
            editor.set_diagnostics(self.diagnostics.clone(), cx)
        });
        self.flow.update(cx, |flow, cx| flow.set_graph(graph, cx));
        self.update_source_dock(cx);
    }

    fn update_source_dock(&mut self, cx: &mut Context<Self>) {
        let buffer = self.active_buffer();
        let lines = buffer
            .content
            .lines()
            .enumerate()
            .map(|(index, text)| (index, text.to_owned()))
            .collect::<Vec<_>>();
        let filename = buffer
            .relative_path
            .as_ref()
            .map(|p| p.display().to_string())
            .or(Some(buffer.name.clone()));
        self.flow
            .update(cx, |flow, cx| flow.set_source_context(filename, lines, cx));
    }

    fn node_selected(&mut self, id: &str, cx: &mut Context<Self>) {
        self.update_source_dock(cx);
        if self.mode != ViewMode::Flow {
            let line = self
                .flow
                .read(cx)
                .graph
                .nodes
                .iter()
                .find(|node| node.id == id)
                .and_then(|node| node.line_range.map(|(start, _)| start + 1));
            if let Some(line) = line {
                self.editor
                    .update(cx, |editor, cx| editor.jump_to_line(line, cx));
            }
        }
    }

    fn sync_tabs(&mut self, cx: &mut Context<Self>) {
        let tabs = self
            .open_buffers
            .iter()
            .enumerate()
            .map(|(index, buffer)| EditorTab {
                id: buffer.id.clone(),
                name: buffer.name.clone(),
                dirty: buffer.dirty,
                active: index == self.active_buffer_index,
            })
            .collect();
        self.editor
            .update(cx, |editor, cx| editor.set_tabs(tabs, cx));
    }

    fn select_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        self.sync_editor_back(cx);
        if let Some(index) = self.open_buffers.iter().position(|buffer| buffer.id == id) {
            self.active_buffer_index = index;
            let buffer = self.open_buffers[index].clone();
            self.editor
                .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
            self.sync_tabs(cx);
            self.refresh_projection(cx);
        }
    }

    fn close_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.open_buffers.len() <= 1 {
            return;
        }
        self.sync_editor_back(cx);
        if let Some(index) = self.open_buffers.iter().position(|buffer| buffer.id == id) {
            self.open_buffers.remove(index);
            self.active_buffer_index =
                active_index_after_close(self.active_buffer_index, index, self.open_buffers.len());
            let buffer = self.active_buffer().clone();
            self.editor
                .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
            self.sync_tabs(cx);
            self.refresh_projection(cx);
        }
    }

    fn save_active(&mut self, cx: &mut Context<Self>) {
        self.sync_editor_back(cx);
        let index = self.active_buffer_index;
        let mut buffer = self.active_buffer().clone();
        if !buffer.savable {
            return;
        }
        let save_result = if buffer
            .relative_path
            .as_ref()
            .is_some_and(|path| path.is_absolute())
        {
            buffer.save_direct_path()
        } else {
            self.workspace.save_buffer(&mut buffer)
        };
        match save_result {
            Ok(()) => {
                self.open_buffers[index] = buffer.clone();
                self.editor.update(cx, |editor, cx| {
                    editor.sync_buffer_preserving_view(buffer.clone(), cx)
                });
                if let (Some(lsp), Some(root), Some(relative)) = (
                    self.lsp.as_mut(),
                    self.workspace.root(),
                    buffer.relative_path.clone(),
                ) {
                    let uri = file_uri(&root.join(relative));
                    let _ = lsp.did_save(&uri, Some(&buffer.content));
                    let _ = lsp.document_symbol(&uri);
                }
                self.sync_tabs(cx);
                self.refresh_projection(cx);
            }
            Err(error) => {
                self.push_output_line(format!("保存失败: {error}"));
                cx.notify();
            }
        }
    }

    fn open_workspace_prompt(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.open_workspace_prompt_async(cx);
    }

    fn open_workspace_prompt_async(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择 Vityo 工作区".into()),
        };
        let task = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = task.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| this.open_workspace_async(path, true, cx));
            }
        })
        .detach();
    }

    fn open_workspace_async(&mut self, root: PathBuf, persist: bool, cx: &mut Context<Self>) {
        self.push_output_line(format!("正在打开工作区 {}", root.display()));
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let mut workspace = WorkspaceManager::new();
            workspace
                .open_root(root.clone())
                .map_err(|error| error.to_string())?;
            let first = workspace
                .fuzzy_find_files("", 50)
                .into_iter()
                .find(|p| is_styio_source(p) || p.extension().is_some_and(|e| e == "toml"));
            let buffer = first.and_then(|path| workspace.open_file(&path).ok());
            Ok::<_, String>((workspace, buffer, root))
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok((workspace, buffer, root)) => {
                let _ = this.update(cx, |this, cx| {
                    this.finish_workspace_open(workspace, buffer, root, persist, cx)
                });
            }
            Err(error) => {
                let _ = this.update(cx, |this, cx| {
                    this.output_lines.push(format!("打开工作区失败: {error}"));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn finish_workspace_open(
        &mut self,
        mut workspace: WorkspaceManager,
        buffer: Option<DocumentBuffer>,
        root: PathBuf,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
        if persist {
            self.workspace_pref.root = Some(root.clone());
            self.workspace_pref.normalize();
            let _ = self.config.write_workspace(&self.workspace_pref);
        }
        if let Ok(entries) = workspace.list_dir(std::path::Path::new("")) {
            self.dir_entries.insert(PathBuf::new(), entries);
        }
        if let Some(receiver) = workspace.start_watcher() {
            self.start_watcher_task(receiver, cx);
        }
        self.workspace = workspace;
        self.workspace_epoch = self.workspace_epoch.saturating_add(1);
        self.lsp = None;
        self.lsp_starting = false;
        self.lsp_version = 1;
        self.expanded_dirs.clear();
        if let Some(buffer) = buffer {
            self.open_buffers = vec![buffer.clone()];
            self.active_buffer_index = 0;
            self.editor
                .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
        }
        self.sync_tabs(cx);
        self.refresh_projection(cx);
        self.probe_toolchains(cx);
        self.reconnect_agent(cx);
    }

    fn start_watcher_task(&mut self, receiver: Receiver<PathBuf>, cx: &mut Context<Self>) {
        let receiver = Arc::new(Mutex::new(receiver));
        cx.spawn(async move |this, cx| {
            loop {
                let receiver = receiver.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        match receiver.lock() {
                            Ok(receiver) => receiver.recv().ok(),
                            Err(_) => None,
                        }
                    })
                    .await;
                let Some(path) = result else { break };
                if this
                    .update(cx, |this, cx| this.external_file_changed(path, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn external_file_changed(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.workspace.refresh_index();
        self.reload_explorer_entries();
        if let Some(index) = self
            .open_buffers
            .iter()
            .position(|buffer| buffer.relative_path.as_ref() == Some(&path) && !buffer.dirty)
            && let Ok(buffer) = self.workspace.open_file(&path)
        {
            self.open_buffers[index] = buffer.clone();
            if index == self.active_buffer_index {
                self.editor
                    .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
            }
            self.sync_tabs(cx);
            self.refresh_projection(cx);
            return;
        }
        cx.notify();
    }

    fn reload_explorer_entries(&mut self) {
        let mut paths = vec![PathBuf::new()];
        paths.extend(self.expanded_dirs.iter().cloned());
        for path in paths {
            if let Ok(entries) = self.workspace.list_dir(&path) {
                self.dir_entries.insert(path, entries);
            }
        }
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if path.is_absolute() {
            self.open_absolute_file(path, cx);
            return;
        }
        self.sync_editor_back(cx);
        if let Some(index) = self
            .open_buffers
            .iter()
            .position(|buffer| buffer.relative_path.as_ref() == Some(&path))
        {
            self.active_buffer_index = index;
            let buffer = self.active_buffer().clone();
            self.editor
                .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
        } else if let Ok(buffer) = self.workspace.open_file(&path) {
            self.open_buffers.push(buffer.clone());
            self.active_buffer_index = self.open_buffers.len() - 1;
            self.editor
                .update(cx, |editor, cx| editor.set_buffer(buffer.clone(), cx));
            if let (Some(lsp), Some(root)) = (self.lsp.as_mut(), self.workspace.root()) {
                let _ = lsp.did_open(
                    &file_uri(&root.join(&path)),
                    &buffer.language,
                    buffer.revision,
                    &buffer.content,
                );
                let _ = lsp.document_symbol(&file_uri(&root.join(&path)));
            }
        }
        self.sync_tabs(cx);
        self.refresh_projection(cx);
    }

    fn probe_toolchains(&mut self, cx: &mut Context<Self>) {
        self.probe_epoch = self.probe_epoch.saturating_add(1);
        let probe_epoch = self.probe_epoch;
        self.execution_route = ExecutionRouteStatus::Probing;
        self.run_strip.update(cx, |strip, cx| {
            strip.set_status(ExecutionRouteStatus::Probing, cx)
        });
        let pref = self.toolchain_pref.clone();
        let root = self.workspace.root().map(|p| p.to_path_buf());
        let task = cx.background_executor().spawn(async move {
            let probes = vec![
                discover_toolchain(ToolchainKind::Pafio, &pref),
                discover_toolchain(ToolchainKind::Styio, &pref),
                discover_toolchain(ToolchainKind::StyioLspd, &pref),
            ];
            let route = execution_route_from_probes(root.as_deref(), &probes);
            (probes, route)
        });
        cx.spawn(async move |this, cx| {
            let (probes, route) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.probe_epoch != probe_epoch {
                    return;
                }
                this.toolchain_probes = probes;
                this.execution_route = route.clone();
                this.run_strip
                    .update(cx, |strip, cx| strip.set_status(route, cx));
                this.maybe_start_lsp(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn maybe_start_lsp(&mut self, cx: &mut Context<Self>) {
        if self.lsp.is_some() || self.lsp_starting {
            return;
        }
        let Some(root) = self.workspace.root().map(|p| p.to_path_buf()) else {
            self.lsp_status = "无工作区".into();
            return;
        };
        let Some(server) = self
            .toolchain_probes
            .iter()
            .find(|probe| probe.kind == ToolchainKind::StyioLspd)
            .and_then(|probe| probe.resolved_path.clone())
        else {
            self.lsp_status = "styio_lspd 未找到 · 本地解析".into();
            return;
        };
        self.lsp_status = "正在连接 styio_lspd…".into();
        self.lsp_starting = true;
        let epoch = self.workspace_epoch;
        let task = cx
            .background_executor()
            .spawn(async move { LspClient::spawn(&server, &root).map_err(|e| e.to_string()) });
        cx.spawn(async move |this, cx| match task.await {
            Ok(mut client) => {
                let _ = this.update(cx, |this, cx| {
                    this.lsp_starting = false;
                    if this.workspace_epoch != epoch {
                        return;
                    }
                    if let (Some(root), Some(relative)) = (
                        this.workspace.root(),
                        this.active_buffer().relative_path.clone(),
                    ) {
                        let buffer = this.active_buffer();
                        let uri = file_uri(&root.join(relative));
                        let _ = client.did_open(
                            &uri,
                            &buffer.language,
                            buffer.revision,
                            &buffer.content,
                        );
                        let _ = client.document_symbol(&uri);
                    }
                    let receiver = client.notifications_receiver();
                    cx.spawn(async move |this, cx| {
                        loop {
                            let receiver = receiver.clone();
                            let notification = cx
                                .background_executor()
                                .spawn(async move {
                                    match receiver.lock() {
                                        Ok(receiver) => receiver.recv().ok(),
                                        Err(_) => None,
                                    }
                                })
                                .await;
                            if notification.is_none() {
                                break;
                            }
                            let alive = this
                                .update(cx, |this, cx| {
                                    if this.workspace_epoch == epoch {
                                        this.refresh_projection(cx);
                                    }
                                })
                                .is_ok();
                            if !alive {
                                break;
                            }
                        }
                    })
                    .detach();
                    this.lsp = Some(client);
                    this.lsp_status = "LIVE".into();
                    this.refresh_projection(cx);
                });
            }
            Err(error) => {
                let _ = this.update(cx, |this, cx| {
                    this.lsp_starting = false;
                    this.lsp_status = format!("Degraded · {error}");
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_execution(&mut self, kind: ExecutionKind, cx: &mut Context<Self>) {
        let settings = runtime_config();
        if self.execution_cancel.is_some() {
            self.push_output_line("已有执行正在进行");
            cx.notify();
            return;
        }
        let ExecutionRouteStatus::Live { pafio, styio } = self.execution_route.clone() else {
            let reason = match &self.execution_route {
                ExecutionRouteStatus::Probing => "执行环境仍在探测".to_owned(),
                ExecutionRouteStatus::Unavailable { reason, .. } => {
                    format!("执行环境不可用: {reason}")
                }
                ExecutionRouteStatus::Live { .. } => unreachable!(),
            };
            self.push_execution_output_line(format!("{reason}；请在设置中配置工具链"));
            cx.notify();
            return;
        };
        let Some(root) = self.workspace.root().map(|p| p.to_path_buf()) else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.execution_cancel = Some(cancel.clone());
        self.execution_kind = Some(kind);
        self.agent_snapshot
            .messages
            .retain(|message| message.id != "execution-live-output");
        self.push_execution_output_line(format!(
            "$ pafio {}",
            match kind {
                ExecutionKind::Run => "run",
                ExecutionKind::Test => "test",
                ExecutionKind::Build => "build",
                ExecutionKind::Check => "check",
            }
        ));
        self.run_strip
            .update(cx, |strip, cx| strip.set_running(true, cx));
        self.flow.update(cx, |flow, cx| {
            flow.flowing = true;
            cx.notify();
        });
        self.set_flow_running(true, cx);
        let (sender, receiver) = channel::<ExecutionEvent>();
        let output_sender = sender.clone();
        let execute_cancel = cancel.clone();
        cx.background_executor()
            .spawn(async move {
                let outcome =
                    run_pafio_command(&root, &pafio, &styio, kind, execute_cancel, move |line| {
                        let _ = output_sender.send(ExecutionEvent::Line(line));
                    });
                let _ = sender.send(ExecutionEvent::Done(outcome));
            })
            .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(
                        settings.ide.ui.agent_poll_interval_ms,
                    ))
                    .await;
                let mut done = None;
                while let Ok(event) = receiver.try_recv() {
                    match event {
                        ExecutionEvent::Line(line) => {
                            let _ = this.update(cx, |this, cx| {
                                this.push_execution_output_line(line);
                                cx.notify();
                            });
                        }
                        ExecutionEvent::Done(outcome) => done = Some(outcome),
                    }
                }
                if let Some(outcome) = done {
                    let _ = this.update(cx, |this, cx| this.finish_execution(outcome, cx));
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn set_flow_running(&mut self, running: bool, cx: &mut Context<Self>) {
        self.flow.update(cx, |flow, cx| {
            for edge in &mut flow.graph.edges {
                edge.hot = running;
            }
            for node in &mut flow.graph.nodes {
                node.status = if running {
                    vityo_core::flow::NodeStatus::Running
                } else {
                    vityo_core::flow::NodeStatus::Idle
                };
            }
            cx.notify();
        });
    }

    fn finish_execution(&mut self, outcome: ExecutionOutcome, cx: &mut Context<Self>) {
        self.execution_cancel = None;
        self.execution_kind = None;
        self.run_strip
            .update(cx, |strip, cx| strip.set_running(false, cx));
        self.set_flow_running(false, cx);
        self.push_output_line(outcome.status_line.clone());
        if let Some(receipt) = &outcome.receipt_summary {
            self.push_output_line(receipt.clone());
        }
        self.agent_snapshot
            .messages
            .push(vityo_core::agent::AgentMessage {
                id: format!("execution-{}", outcome.duration_ms),
                role: vityo_core::agent::AgentRole::Receipt,
                text: format!(
                    "{:?}: {} ({} ms)",
                    outcome.kind, outcome.status_line, outcome.duration_ms
                ),
                demo: false,
            });
        cx.notify();
    }

    fn stop_execution(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.execution_cancel {
            cancel.store(true, Ordering::SeqCst);
            self.push_output_line("正在停止执行…");
            cx.notify();
        }
    }

    fn refresh_virtual_agent_catalog(&mut self, cx: &mut Context<Self>) {
        if self.va_refreshing {
            return;
        }
        self.va_refreshing = true;
        self.va_status = "正在刷新本地 Virtual-Agent 目录…".into();
        cx.spawn(async move |this, cx| {
            let discovered = cx
                .background_executor()
                .spawn(async move { VirtualAgentCatalog::discover() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.va_refreshing = false;
                match discovered {
                    Ok(catalog) => {
                        let installed = catalog.installed_agent_count();
                        let profiles = catalog.profile_count();
                        this.va_status = match catalog.link_mode() {
                            VaLinkMode::Ready => format!(
                                "va serve · a4aa.v1 · {installed} 个已安装 Agent · {profiles} 个 Profile"
                            ),
                            VaLinkMode::Running => format!(
                                "va serve 运行中 · {installed} 个已安装 Agent · {profiles} 个 Profile"
                            ),
                            VaLinkMode::Unavailable(reason) | VaLinkMode::Error(reason) => reason,
                        };
                        this.va_catalog = catalog;
                        let selection_valid = this.agent_selection.as_ref().is_some_and(|selection| {
                            this.va_catalog.agents.iter().any(|agent| {
                                agent.id == selection.agent_id
                                    && !agent.profiles.is_empty()
                                    && (agent.models.is_empty()
                                        || agent.models.iter().any(|model| model.id == selection.model))
                            })
                        });
                        if !selection_valid {
                            this.agent_selection = this.va_catalog.default_selection();
                            if let Some(selection) = this.agent_selection.clone() {
                                let _ = save_agent_selection(&this.config, &selection);
                            }
                        }
                        if this.agent_selection.is_some()
                            && this.va_catalog.va_bin.is_some()
                            && !matches!(
                                this.agent_snapshot.mode,
                                Some(AgentLinkMode::Live | AgentLinkMode::Connecting)
                            )
                        {
                            this.agent_snapshot.mode = Some(AgentLinkMode::Ready);
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        this.va_status = format!("Virtual-Agent 目录刷新失败: {error}");
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn active_agent_cwd(&self) -> PathBuf {
        let buffer = self.active_buffer();
        if let Some(relative) = &buffer.relative_path {
            if relative.is_absolute() {
                if let Some(parent) = relative.parent() {
                    return parent.to_path_buf();
                }
            } else if let Some(root) = self.workspace.root() {
                return root
                    .join(relative)
                    .parent()
                    .map(|path| path.to_path_buf())
                    .unwrap_or_else(|| root.to_path_buf());
            }
        }
        self.workspace
            .root()
            .map(|root| root.to_path_buf())
            .or_else(|| self.workspace_pref.attached_roots.first().cloned())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn reconnect_agent(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.agent_selection.clone() else {
            self.agent_snapshot.mode = Some(AgentLinkMode::Unconfigured);
            cx.notify();
            return;
        };
        let resolved = match self.va_catalog.resolve_selection(&selection) {
            Ok(resolved) => resolved,
            Err(error) => {
                self.agent_snapshot.mode = Some(AgentLinkMode::Failed(error.to_string()));
                cx.notify();
                return;
            }
        };
        if self.va_catalog.va_bin.is_none() {
            self.agent_snapshot.mode = Some(AgentLinkMode::Unconfigured);
            cx.notify();
            return;
        }
        self.agent_connect_attempted = true;
        self.agent_generation = self.agent_generation.saturating_add(1);
        let generation = self.agent_generation;
        let prompt_model = resolved
            .patch
            .as_ref()
            .and_then(|patch| patch.get("model"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| selection.model.clone());
        let _ = self.agent.commands.send(AgentCommand::Connect {
            generation,
            profile_id: resolved.profile_id,
            patch: resolved.patch,
            cwd: self.active_agent_cwd(),
            model: Some(prompt_model),
            effort: selection
                .effort
                .as_deref()
                .map(|effort| effort.to_ascii_lowercase()),
        });
        cx.notify();
    }

    fn handle_agent_event(&mut self, event: AgentWorkerEvent, cx: &mut Context<Self>) {
        match event {
            AgentWorkerEvent::Snapshot(snapshot) => {
                self.agent_snapshot.mode = match snapshot.mode {
                    Some(AgentLinkMode::Unconfigured)
                        if self.agent_selection.is_some() && self.va_catalog.va_bin.is_some() =>
                    {
                        Some(AgentLinkMode::Ready)
                    }
                    mode => mode,
                };
            }
            AgentWorkerEvent::Va { generation, event } => {
                if generation == self.agent_generation {
                    self.handle_va_event(event, cx)
                }
            }
            AgentWorkerEvent::TurnFinished { generation, result }
                if generation == self.agent_generation =>
            {
                self.agent_streaming = false;
                match result {
                    Ok(outcome) => {
                        if let Some(text) = outcome.get("text").and_then(serde_json::Value::as_str)
                        {
                            let current = self
                                .agent_snapshot
                                .messages
                                .iter()
                                .find(|message| message.id == "va-streaming-assistant")
                                .map(|message| message.text.clone())
                                .unwrap_or_default();
                            if current.is_empty() && !text.is_empty() {
                                self.streaming_assistant_message().text.push_str(text);
                            } else if text.len() > current.len() && text.starts_with(&current) {
                                self.streaming_assistant_message()
                                    .text
                                    .push_str(&text[current.len()..]);
                            }
                        }
                    }
                    Err(error) => {
                        let text = format!("Agent 请求失败: {error}");
                        if !self
                            .agent_snapshot
                            .messages
                            .iter()
                            .rev()
                            .take(3)
                            .any(|message| message.text.ends_with(&error))
                        {
                            self.push_agent_message(
                                vityo_core::agent::AgentRole::System,
                                text,
                                false,
                            );
                        }
                    }
                }
                self.finalize_streaming_message();
            }
            AgentWorkerEvent::TurnFinished { .. } => {}
            AgentWorkerEvent::Error(error) => self.push_agent_message(
                vityo_core::agent::AgentRole::System,
                format!("Agent 错误: {error}"),
                false,
            ),
        }
        cx.notify();
    }

    fn push_agent_message(&mut self, role: vityo_core::agent::AgentRole, text: String, demo: bool) {
        self.agent_snapshot
            .messages
            .push(vityo_core::agent::AgentMessage {
                id: format!("va-message-{}", self.agent_snapshot.messages.len()),
                role,
                text,
                demo,
            });
    }

    fn streaming_assistant_message(&mut self) -> &mut vityo_core::agent::AgentMessage {
        const STREAM_ID: &str = "va-streaming-assistant";
        if !self
            .agent_snapshot
            .messages
            .iter()
            .any(|message| message.id == STREAM_ID)
        {
            self.agent_snapshot
                .messages
                .push(vityo_core::agent::AgentMessage {
                    id: STREAM_ID.into(),
                    role: vityo_core::agent::AgentRole::Agent,
                    text: String::new(),
                    demo: false,
                });
        }
        self.agent_snapshot
            .messages
            .iter_mut()
            .find(|message| message.id == STREAM_ID)
            .expect("streaming message inserted")
    }

    fn finalize_streaming_message(&mut self) {
        const STREAM_ID: &str = "va-streaming-assistant";
        if let Some(index) = self
            .agent_snapshot
            .messages
            .iter()
            .position(|message| message.id == STREAM_ID)
        {
            if self.agent_snapshot.messages[index].text.trim().is_empty() {
                self.agent_snapshot.messages.remove(index);
            } else {
                self.agent_snapshot.messages[index].id = format!(
                    "va-assistant-complete-{}",
                    self.agent_snapshot.messages.len()
                );
            }
        }
    }

    fn handle_va_event(
        &mut self,
        event: vityo_core::virtual_agent::VaEvent,
        _cx: &mut Context<Self>,
    ) {
        use vityo_core::virtual_agent::VaEvent;
        match event {
            VaEvent::TextDelta(delta) => {
                self.streaming_assistant_message().text.push_str(&delta);
            }
            VaEvent::ToolActivity(summary) => {
                self.push_agent_message(
                    vityo_core::agent::AgentRole::Receipt,
                    format!("工具活动: {summary}"),
                    false,
                );
            }
            VaEvent::Status(status) => {
                self.push_output_line(format!("AGENT: {status}"));
            }
            VaEvent::TurnComplete { .. } => {
                self.agent_streaming = false;
            }
            VaEvent::Error(error) => {
                if !self
                    .agent_snapshot
                    .messages
                    .iter()
                    .rev()
                    .take(3)
                    .any(|message| message.text.ends_with(&error))
                {
                    self.push_agent_message(
                        vityo_core::agent::AgentRole::System,
                        format!("Agent 错误: {error}"),
                        false,
                    );
                }
            }
            VaEvent::PermissionRequest {
                rpc_id,
                title,
                options,
            } => {
                let request_id = serde_json::to_string(&rpc_id).unwrap_or_else(|_| "null".into());
                if !self
                    .agent_snapshot
                    .permissions
                    .iter()
                    .any(|permission| permission.request_id == request_id)
                {
                    self.agent_snapshot
                        .permissions
                        .push(vityo_core::agent::PendingPermission {
                            request_id,
                            title,
                            options,
                        });
                }
            }
            VaEvent::ServerClosed => {
                self.agent_streaming = false;
                self.agent_snapshot.mode = Some(AgentLinkMode::Failed("va serve closed".into()));
            }
        }
    }

    fn send_agent_prompt(&mut self, text: String, cx: &mut Context<Self>) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if self.agent_streaming {
            self.push_output_line("Agent 仍在运行，可先停止当前请求");
            cx.notify();
            return;
        }
        let availability = if self.va_catalog.va_bin.is_none() {
            Some("未找到 va；请先安装 Virtual-Agent")
        } else if self.agent_selection.is_none() || self.va_catalog.profile_count() == 0 {
            Some("未找到可用本地 Agent Profile；请先使用 va init / va profile add 注册本地 Agent")
        } else {
            None
        };
        if let Some(message) = availability {
            self.push_agent_message(vityo_core::agent::AgentRole::System, message.into(), false);
            cx.notify();
            return;
        }
        if !matches!(self.agent_snapshot.mode, Some(AgentLinkMode::Live)) {
            self.reconnect_agent(cx);
        }
        self.push_agent_message(vityo_core::agent::AgentRole::User, text.clone(), false);
        self.agent_streaming = true;
        let generation = self.agent_generation;
        let _ = self
            .agent
            .commands
            .send(AgentCommand::Prompt { text, generation });
        cx.notify();
    }

    fn update_agent_selection(&mut self, selection: AgentSelection, cx: &mut Context<Self>) {
        self.agent_selection = Some(selection.clone());
        if let Err(error) = save_agent_selection(&self.config, &selection) {
            self.va_status = format!("Agent 选择保存失败: {error}");
        }
        self.agent_streaming = false;
        self.agent_generation = self.agent_generation.saturating_add(1);
        let _ = self.agent.commands.send(AgentCommand::Disconnect);
        cx.notify();
    }

    fn choose_catalog_agent(&mut self, agent_id: &str, cx: &mut Context<Self>) {
        if self
            .agent_selection
            .as_ref()
            .is_some_and(|selection| selection.agent_id == agent_id)
        {
            cx.notify();
            return;
        }
        let Some(agent) = self
            .va_catalog
            .agents
            .iter()
            .find(|agent| agent.id == agent_id)
        else {
            return;
        };
        let Some(profile) = agent.profiles.first() else {
            return;
        };
        self.update_agent_selection(
            AgentSelection {
                agent_id: agent.id.clone(),
                profile_id: profile.id.clone(),
                model: profile.model.clone().unwrap_or_else(|| profile.id.clone()),
                effort: profile.effort.clone(),
                fast: profile.fast,
            },
            cx,
        );
    }

    fn choose_catalog_model(&mut self, model_id: &str, cx: &mut Context<Self>) {
        let Some(mut selection) = self.agent_selection.clone() else {
            return;
        };
        let Some(agent) = self
            .va_catalog
            .agents
            .iter()
            .find(|agent| agent.id == selection.agent_id)
        else {
            return;
        };
        let Some(model) = agent.models.iter().find(|model| model.id == model_id) else {
            return;
        };
        if selection.model == model.id {
            cx.notify();
            return;
        }
        selection.model = model.id.clone();
        selection.profile_id = model.default_profile_id.clone();
        let current_effort = selection.effort.clone();
        selection.effort = current_effort
            .filter(|effort| model.efforts.iter().any(|available| available == effort))
            .or_else(|| {
                agent
                    .profiles
                    .iter()
                    .find(|profile| profile.id == model.default_profile_id)
                    .and_then(|profile| profile.effort.clone())
            })
            .or_else(|| model.efforts.first().cloned());
        if !model.supports_fast {
            selection.fast = false;
        }
        self.update_agent_selection(selection, cx);
    }

    fn choose_catalog_effort(&mut self, effort: &str, cx: &mut Context<Self>) {
        let Some(mut selection) = self.agent_selection.clone() else {
            return;
        };
        if selection.effort.as_deref() == Some(effort) {
            cx.notify();
            return;
        }
        selection.effort = Some(effort.to_owned());
        self.update_agent_selection(selection, cx);
    }

    fn toggle_catalog_fast(&mut self, cx: &mut Context<Self>) {
        let Some(mut selection) = self.agent_selection.clone() else {
            return;
        };
        selection.fast = !selection.fast;
        self.update_agent_selection(selection, cx);
    }

    fn cancel_agent_prompt(&mut self, cx: &mut Context<Self>) {
        let _ = self.agent.commands.send(AgentCommand::Cancel);
        cx.notify();
    }

    fn save_toolchain_settings(&mut self, cx: &mut Context<Self>) {
        self.toolchain_pref.pafio_bin = non_empty_path(self.pafio_input.read(cx).text());
        self.toolchain_pref.styio_bin = non_empty_path(self.styio_input.read(cx).text());
        self.toolchain_pref.styio_lspd_bin = non_empty_path(self.lsp_input.read(cx).text());
        match self.config.write_toolchain(&self.toolchain_pref) {
            Ok(()) => {
                self.toolchain_status = "工具链配置已保存，正在重新探测".into();
                self.probe_toolchains(cx);
            }
            Err(error) => self.toolchain_status = format!("工具链配置保存失败: {error}"),
        }
        cx.notify();
    }

    fn browse_binary(&mut self, kind: ToolchainKind, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择工具链二进制".into()),
        };
        let task = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = task.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| {
                    let text = path.display().to_string();
                    match kind {
                        ToolchainKind::Pafio => this
                            .pafio_input
                            .update(cx, |input, cx| input.set_text_idle(text, cx)),
                        ToolchainKind::Styio => this
                            .styio_input
                            .update(cx, |input, cx| input.set_text_idle(text, cx)),
                        ToolchainKind::StyioLspd => this
                            .lsp_input
                            .update(cx, |input, cx| input.set_text_idle(text, cx)),
                    }
                });
            }
        })
        .detach();
    }

    fn filtered_quick_files(&self, query: &str, limit: usize) -> Vec<PathBuf> {
        self.quick_file_cache
            .iter()
            .filter(|path| {
                query.trim().is_empty()
                    || crate::palette::fuzzy_match(query, &path.display().to_string())
            })
            .take(limit)
            .cloned()
            .collect()
    }

    fn quick_query_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.quick_input.read(cx).text().to_owned();
        if query != self.quick_query {
            self.quick_query = query.clone();
            let files = self.filtered_quick_files(&query, 12);
            self.quick_items =
                filter_palette(&query, files, runtime_config().ide.ui.quick_open_results);
            self.quick_selected = 0;
        }
    }

    fn rebuild_quick_file_cache(&mut self) {
        let mut files = collect_attached_files(&self.workspace_pref.attached_roots);
        if files.is_empty()
            && let Some(root) = self.workspace.root()
        {
            collect_files(root, 0, &mut files);
        }
        self.quick_file_cache = files;
    }

    fn rebuild_quick_items(&mut self, cx: &mut Context<Self>) {
        let query = self.quick_input.read(cx).text().to_owned();
        self.quick_query = query.clone();
        let files = self.filtered_quick_files(&query, 12);
        self.quick_items =
            filter_palette(&query, files, runtime_config().ide.ui.quick_open_results);
        self.quick_selected = 0;
    }

    fn execute_quick_selection(&mut self, cx: &mut Context<Self>) {
        self.quick_query_changed(cx);
        let Some(item) = self.quick_items.get(self.quick_selected).cloned() else {
            return;
        };
        match item {
            PaletteItem::File(path) => self.open_file(path, cx),
            PaletteItem::Command(command) => self.execute_command(command, cx),
        }
        dismiss_overlays(
            &mut self.quick_open,
            &mut self.settings_open,
            &mut self.explorer_open,
        );
        cx.notify();
    }

    fn execute_command(&mut self, command: PaletteCommand, cx: &mut Context<Self>) {
        match command {
            PaletteCommand::ToggleTheme => self.toggle_theme(cx),
            PaletteCommand::ShowFlow => self.set_mode(ViewMode::Flow, cx),
            PaletteCommand::ShowCode => self.set_mode(ViewMode::Code, cx),
            PaletteCommand::OpenWorkspace => self.open_workspace_prompt_async(cx),
            PaletteCommand::Run => self.start_execution(ExecutionKind::Run, cx),
            PaletteCommand::Test => self.start_execution(ExecutionKind::Test, cx),
            PaletteCommand::ToggleSettings => self.settings_open = !self.settings_open,
        }
        cx.notify();
    }

    fn quick_key(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick_open {
            return;
        }
        self.quick_query_changed(cx);
        match event.keystroke.key.as_str() {
            "down" => {
                self.quick_selected =
                    move_selection(self.quick_selected, self.quick_items.len(), true)
            }
            "up" => {
                self.quick_selected =
                    move_selection(self.quick_selected, self.quick_items.len(), false)
            }
            "enter" => self.execute_quick_selection(cx),
            "escape" => self.quick_open = false,
            _ => return,
        }
        cx.notify();
    }

    fn quick_open(&mut self, _: &QuickOpen, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_open = !self.quick_open;
        if self.quick_open {
            let focus = self.quick_input.focus_handle(cx);
            window.focus(&focus, cx);
            self.rebuild_quick_file_cache();
            self.rebuild_quick_items(cx);
        }
        cx.notify();
    }

    fn toggle_explorer(&mut self, _: &ToggleExplorer, _w: &mut Window, cx: &mut Context<Self>) {
        self.explorer_open = !self.explorer_open;
        cx.notify();
    }
    fn toggle_settings(&mut self, _: &ToggleSettings, _w: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = !self.settings_open;
        cx.notify();
    }
    fn close_overlay(&mut self, _: &CloseOverlay, _w: &mut Window, cx: &mut Context<Self>) {
        self.agent_selector_open = false;
        dismiss_overlays(
            &mut self.quick_open,
            &mut self.settings_open,
            &mut self.explorer_open,
        );
        cx.notify();
    }
    fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.update_run_strip_placement(cx);
        cx.notify();
    }

    fn update_run_strip_placement(&mut self, cx: &mut Context<Self>) {
        let dense = self.mode == ViewMode::Code;
        self.run_strip.update(cx, |strip, cx| {
            strip.dense = dense;
            cx.notify();
        });
        self.flow.update(cx, |flow, cx| {
            flow.set_run_strip(
                (self.mode != ViewMode::Code).then(|| self.run_strip.clone()),
                cx,
            )
        });
        self.editor.update(cx, |editor, cx| {
            editor.set_run_strip(
                (self.mode == ViewMode::Code).then(|| self.run_strip.clone()),
                cx,
            )
        });
    }

    fn toggle_theme_action(
        &mut self,
        _: &ToggleTheme,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_theme(cx);
    }

    fn open_workspace_action(
        &mut self,
        _: &OpenWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_prompt(window, cx);
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        cx.global_mut::<VityoTheme>().toggle();
        let pref = if cx.global::<VityoTheme>().mode() == ThemeMode::Dark {
            ThemePref::Dark
        } else {
            ThemePref::Light
        };
        let _ = self.config.write_theme(pref);
        cx.refresh_windows();
    }

    fn load_directory_entries(&mut self, path: &PathBuf) {
        match read_entries(path) {
            Ok(entries) => {
                self.dir_entries.insert(path.clone(), entries);
                self.dir_errors.remove(path);
            }
            Err(error) => {
                self.dir_errors.insert(path.clone(), error);
            }
        }
    }

    fn toggle_directory(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.expanded_dirs.contains(&path) {
            self.expanded_dirs.remove(&path);
        } else {
            if !self.dir_entries.contains_key(&path) {
                self.load_directory_entries(&path);
            }
            self.expanded_dirs.insert(path);
        }
        cx.notify();
    }

    fn attach_directory(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let root = root.canonicalize().unwrap_or(root);
        if attach_root_to_pref(&mut self.workspace_pref, root.clone()) {
            let _ = self.config.write_workspace(&self.workspace_pref);
        }
        self.load_directory_entries(&root);
        self.expanded_dirs.insert(root);
        self.rebuild_quick_file_cache();
        cx.notify();
    }

    fn attach_directory_prompt(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("添加目录".into()),
        };
        let task = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = task.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| this.attach_directory(path, cx));
            }
        })
        .detach();
    }

    fn remove_attached_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.workspace_pref
            .attached_roots
            .retain(|path| path != &root);
        let _ = self.config.write_workspace(&self.workspace_pref);
        self.expanded_dirs.remove(&root);
        self.dir_entries.remove(&root);
        self.dir_errors.remove(&root);
        self.rebuild_quick_file_cache();
        cx.notify();
    }

    fn open_absolute_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(root) = self.workspace.root().map(|root| root.to_path_buf())
            && let Ok(relative) = path.strip_prefix(&root)
        {
            self.open_file(relative.to_path_buf(), cx);
            self.explorer_open = false;
            cx.notify();
            return;
        }
        self.sync_editor_back(cx);
        if let Some(index) = self
            .open_buffers
            .iter()
            .position(|buffer| buffer.relative_path.as_ref() == Some(&path))
        {
            self.active_buffer_index = index;
        } else if let Ok(buffer) = DocumentBuffer::open_path(&path) {
            self.open_buffers.push(buffer);
            self.active_buffer_index = self.open_buffers.len() - 1;
        }
        let buffer = self.active_buffer().clone();
        self.editor
            .update(cx, |editor, cx| editor.set_buffer(buffer, cx));
        self.sync_tabs(cx);
        self.refresh_projection(cx);
        self.explorer_open = false;
        cx.notify();
    }
}

fn dismiss_overlays(quick_open: &mut bool, settings_open: &mut bool, files_open: &mut bool) {
    *quick_open = false;
    *settings_open = false;
    *files_open = false;
}

fn active_index_after_close(active: usize, closed: usize, remaining_len: usize) -> usize {
    if closed < active {
        active - 1
    } else if closed == active {
        closed.min(remaining_len.saturating_sub(1))
    } else {
        active
    }
}

fn attach_root_to_pref(pref: &mut vityo_core::config::WorkspacePref, root: PathBuf) -> bool {
    if pref.attached_roots.contains(&root) {
        return false;
    }
    pref.attached_roots.push(root);
    pref.normalize();
    true
}

fn collect_attached_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        let mut root_files = Vec::new();
        collect_files(root, 0, &mut root_files);
        files.extend(root_files);
    }
    files.sort();
    files.dedup();
    files
}

fn collect_files(dir: &std::path::Path, depth: usize, files: &mut Vec<PathBuf>) {
    if depth > 5 || files.len() >= 300 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if files.len() >= 300 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            collect_files(&path, depth + 1, files);
        } else {
            files.push(path);
        }
    }
}

fn read_entries(path: &PathBuf) -> Result<Vec<WorkspaceEntry>, String> {
    let read = std::fs::read_dir(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            "系统未授权访问此目录，请在系统设置→隐私与安全性中允许 Vityo".to_owned()
        } else {
            format!("无法读取目录: {error}")
        }
    })?;
    let mut entries = Vec::new();
    for item in read {
        let item = item.map_err(|error| format!("无法读取目录项: {error}"))?;
        let item_path = item.path();
        let metadata = item
            .metadata()
            .map_err(|error| format!("无法读取目录项元数据: {error}"))?;
        entries.push(WorkspaceEntry {
            name: item.file_name().to_string_lossy().into_owned(),
            relative_path: item_path,
            is_dir: metadata.is_dir(),
            size_bytes: metadata.len(),
        });
    }
    entries.sort_by_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(entries)
}

fn execution_route_from_probes(
    root: Option<&std::path::Path>,
    probes: &[ToolchainProbeResult],
) -> ExecutionRouteStatus {
    let Some(root) = root else {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::WorkspaceMissing,
            reason: "no workspace is open".into(),
        };
    };
    if !root.join("pafio.toml").is_file() {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ManifestMissing,
            reason: "pafio.toml is missing".into(),
        };
    }
    let pafio = probes
        .iter()
        .find(|probe| probe.kind == ToolchainKind::Pafio);
    let styio = probes
        .iter()
        .find(|probe| probe.kind == ToolchainKind::Styio);
    let missing = [(ToolchainKind::Pafio, pafio), (ToolchainKind::Styio, styio)]
        .into_iter()
        .filter_map(|(kind, probe)| {
            probe
                .and_then(|probe| probe.resolved_path.as_ref())
                .is_none()
                .then_some(kind)
        })
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ToolchainMissing(missing),
            reason: "required toolchain binaries were not found".into(),
        };
    }
    if let Some(error) = pafio
        .and_then(|probe| probe.error.clone())
        .or_else(|| styio.and_then(|probe| probe.error.clone()))
    {
        return ExecutionRouteStatus::Unavailable {
            cause: ExecutionUnavailableCause::ProbeFailed(error.clone()),
            reason: error,
        };
    }
    ExecutionRouteStatus::Live {
        pafio: pafio.and_then(|probe| probe.resolved_path.clone()).unwrap(),
        styio: styio.and_then(|probe| probe.resolved_path.clone()).unwrap(),
    }
}

fn non_empty_path(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

impl gpui::Focusable for Workbench {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Workbench {
    fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        cx.global_mut::<VityoTheme>().set_mode(mode);
        let pref = if mode == ThemeMode::Dark {
            ThemePref::Dark
        } else {
            ThemePref::Light
        };
        let _ = self.config.write_theme(pref);
        cx.refresh_windows();
    }

    fn titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let bay = if cfg!(target_os = "macos") {
            80.0
        } else {
            12.0
        };
        let tabs: Vec<_> = self
            .open_buffers
            .iter()
            .enumerate()
            .map(|(index, buffer)| {
                let id = buffer.id.clone();
                let close_id = buffer.id.clone();
                let active = index == self.active_buffer_index;
                let group_name = format!("titlebar-tab-hover-{index}");
                div()
                    .id(("titlebar-tab", index))
                    .group(group_name.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if active {
                        palette.accent
                    } else {
                        palette.border
                    })
                    .bg(if active {
                        palette.surface_elevated
                    } else {
                        palette.surface_bar
                    })
                    .cursor_pointer()
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_size(px(11.0))
                            .text_color(if active {
                                palette.text_primary
                            } else {
                                palette.text_secondary
                            })
                            .child(buffer.name.clone()),
                    )
                    .when(buffer.dirty, |el| {
                        el.child(div().size(px(6.0)).rounded_full().bg(palette.accent))
                    })
                    .when(self.open_buffers.len() > 1, |el| {
                        el.child(
                            div()
                                .id(("close-titlebar-tab", index))
                                .font_family(FONT_MONO)
                                .text_size(px(10.0))
                                .text_color(palette.text_muted)
                                .cursor_pointer()
                                .opacity(0.0)
                                .group_hover(group_name, |el| el.opacity(1.0))
                                .child(Icon::new(IconName::X).size(10.0).color(palette.text_muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(&close_id, cx);
                                })),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(&id, cx)))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .items_center()
            .h(px(40.0))
            .bg(palette.surface_bar)
            .border_b_1()
            .border_color(palette.border)
            .child(div().w(px(bay)))
            .child(
                div()
                    .id("titlebar-tab-strip")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.0))
                    .pl(px(12.0))
                    .overflow_x_scroll()
                    .children(tabs),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("quick-search")
                    .w(px(220.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .mx(px(4.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.surface_elevated)
                    .cursor_pointer()
                    .hover(|el| el.bg(palette.hover))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(IconName::MagnifyingGlass)
                            .size(14.0)
                            .color(palette.text_muted),
                    )
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .text_size(px(12.0))
                            .text_color(palette.text_muted)
                            .child("搜索…"),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.quick_open(&QuickOpen, w, cx))),
            )
            .when(!self.agent_open, |el| {
                el.child(
                    Button::new("reopen-agent", "Agent")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent_open = true;
                            cx.notify();
                        })),
                )
            })
            .child(div().w(px(10.0)))
    }

    fn activity_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let item = |id: &'static str, icon: IconName, active: bool| -> gpui::Stateful<gpui::Div> {
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .w(px(38.0))
                .h(px(38.0))
                .mx(px(5.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|el| el.bg(palette.hover))
                .when(active, |el| {
                    el.bg(palette.surface_elevated).child(
                        div()
                            .absolute()
                            .left(px(-5.0))
                            .top(px(7.0))
                            .bottom(px(7.0))
                            .w(px(2.0))
                            .bg(palette.accent),
                    )
                })
                .child(Icon::new(icon).size(19.0).color(if active {
                    palette.text_primary
                } else {
                    palette.text_secondary
                }))
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .items_center()
            .w(px(48.0))
            .h_full()
            .py(px(8.0))
            .gap(px(5.0))
            .bg(palette.surface_bar)
            .border_r_1()
            .border_color(palette.border)
            .child(
                item("nav-canvas", IconName::Graph, self.mode == ViewMode::Flow)
                    .on_click(cx.listener(|this, _, _, cx| this.set_mode(ViewMode::Flow, cx))),
            )
            .child(
                item("nav-source", IconName::Code, self.mode == ViewMode::Code)
                    .on_click(cx.listener(|this, _, _, cx| this.set_mode(ViewMode::Code, cx))),
            )
            .child(
                item("nav-files", IconName::Folders, self.explorer_open).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.explorer_open = !this.explorer_open;
                        cx.notify();
                    },
                )),
            )
            .child(div().flex_1())
            .child(
                item(
                    "nav-theme",
                    if cx.global::<VityoTheme>().mode() == ThemeMode::Dark {
                        IconName::Moon
                    } else {
                        IconName::Sun
                    },
                    false,
                )
                .on_click(
                    cx.listener(|this, _, w, cx| this.toggle_theme_action(&ToggleTheme, w, cx)),
                ),
            )
            .child(
                item("nav-settings", IconName::GearSix, self.settings_open).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.settings_open = !this.settings_open;
                        cx.notify();
                    },
                )),
            )
    }

    fn explorer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (root_index, root) in self.workspace_pref.attached_roots.iter().enumerate() {
            let root_expanded = self.expanded_dirs.contains(root);
            let root_for_toggle = root.clone();
            let root_for_remove = root.clone();
            rows.push(
                div()
                    .id(("attached-root", root_index))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .h(px(28.0))
                    .px(px(7.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|el| el.bg(palette.hover))
                    .child(
                        Icon::new(if root_expanded {
                            IconName::CaretDown
                        } else {
                            IconName::CaretRight
                        })
                        .size(10.0)
                        .color(palette.accent),
                    )
                    .child(Icon::new(IconName::Folder).size(12.0).color(palette.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_SANS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(10.0))
                            .text_color(palette.text_primary)
                            .whitespace_nowrap()
                            .child(root.display().to_string()),
                    )
                    .child(
                        div()
                            .id(("remove-attached-root", root_index))
                            .child(Icon::new(IconName::X).size(10.0).color(palette.text_muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_attached_root(root_for_remove.clone(), cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_directory(root_for_toggle.clone(), cx)
                    }))
                    .into_any_element(),
            );
            if let Some(error) = self.dir_errors.get(root) {
                rows.push(
                    div()
                        .px(px(24.0))
                        .py(px(4.0))
                        .font_family(FONT_MONO)
                        .text_size(px(9.0))
                        .text_color(palette.red)
                        .child(error.clone())
                        .into_any_element(),
                );
            }
            if root_expanded {
                fn append_children(
                    parent: &PathBuf,
                    depth: usize,
                    workbench: &Workbench,
                    palette: &vityo_theme::ThemePalette,
                    cx: &mut Context<Workbench>,
                    rows: &mut Vec<AnyElement>,
                ) {
                    if let Some(error) = workbench.dir_errors.get(parent) {
                        rows.push(
                            div()
                                .pl(px(10.0 + depth as f32 * 14.0))
                                .py(px(3.0))
                                .font_family(FONT_MONO)
                                .text_size(px(9.0))
                                .text_color(palette.red)
                                .child(error.clone())
                                .into_any_element(),
                        );
                        return;
                    }
                    let Some(entries) = workbench.dir_entries.get(parent) else {
                        return;
                    };
                    for (entry_index, entry) in entries.iter().enumerate() {
                        let path = entry.relative_path.clone();
                        let click_path = entry.relative_path.clone();
                        let is_dir = entry.is_dir;
                        let expanded = workbench.expanded_dirs.contains(&entry.relative_path);
                        rows.push(
                            div()
                                .id(("attached-entry", rows.len() + entry_index))
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .h(px(25.0))
                                .pl(px(10.0 + depth as f32 * 14.0))
                                .pr(px(7.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .hover(|el| el.bg(palette.hover))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(2.0))
                                        .when(is_dir, |el| {
                                            el.child(
                                                Icon::new(if expanded {
                                                    IconName::CaretDown
                                                } else {
                                                    IconName::CaretRight
                                                })
                                                .size(9.0)
                                                .color(palette.accent),
                                            )
                                            .child(
                                                Icon::new(IconName::Folder)
                                                    .size(11.0)
                                                    .color(palette.accent),
                                            )
                                        })
                                        .when(!is_dir, |el| {
                                            el.child(
                                                Icon::new(IconName::FileCode)
                                                    .size(12.0)
                                                    .color(palette.text_muted),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.0))
                                        .text_color(palette.text_secondary)
                                        .whitespace_nowrap()
                                        .child(entry.name.clone()),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if is_dir {
                                        this.toggle_directory(path.clone(), cx);
                                    } else {
                                        this.open_absolute_file(click_path.clone(), cx);
                                    }
                                }))
                                .into_any_element(),
                        );
                        if is_dir && expanded {
                            append_children(
                                &entry.relative_path,
                                depth + 1,
                                workbench,
                                palette,
                                cx,
                                rows,
                            );
                        }
                    }
                }
                append_children(root, 1, self, &palette, cx, &mut rows);
            }
        }
        if self.workspace_pref.attached_roots.is_empty() {
            rows.push(
                div()
                    .p(px(10.0))
                    .font_family(FONT_MONO)
                    .text_size(px(10.0))
                    .text_color(palette.text_muted)
                    .child("尚未添加目录")
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(10.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface_card)
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(38.0))
                    .px(px(9.0))
                    .gap(px(6.0))
                    .border_b_1()
                    .border_color(palette.border)
                    .child(
                        div()
                            .flex_1()
                            .font_family(FONT_SANS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(11.0))
                            .text_color(palette.text_primary)
                            .child("目录"),
                    )
                    .child(
                        Button::new("attach-directory", "+ 添加目录")
                            .variant(ButtonVariant::Ghost)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.attach_directory_prompt(cx)),
                            ),
                    )
                    .child(
                        div()
                            .id("close-files-popover")
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(|el| el.bg(palette.hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::X)
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.explorer_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("attached-directory-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(5.0))
                    .children(rows),
            )
    }

    fn stage(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_hidden()
            .when(self.mode == ViewMode::Code, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(self.editor.clone()),
                )
            })
            .when(self.mode != ViewMode::Code, |el| {
                el.child(self.flow.clone())
            })
    }

    fn settings_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let selection_summary = self
            .agent_selection
            .as_ref()
            .map(|selection| {
                let agent = self
                    .va_catalog
                    .agents
                    .iter()
                    .find(|agent| agent.id == selection.agent_id)
                    .map(|agent| agent.display_name.as_str())
                    .unwrap_or(selection.agent_id.as_str());
                format!(
                    "{} · {} · {}{}",
                    agent,
                    selection.model,
                    selection.effort.as_deref().unwrap_or("默认"),
                    if selection.fast { " · Fast" } else { "" }
                )
            })
            .unwrap_or_else(|| "未选择本地 Agent".into());
        let probe_rows: Vec<_> = self
            .toolchain_probes
            .iter()
            .map(|probe| {
                let name = match probe.kind {
                    ToolchainKind::Pafio => "pafio",
                    ToolchainKind::Styio => "styio",
                    ToolchainKind::StyioLspd => "styio_lspd",
                };
                let status = probe
                    .version
                    .clone()
                    .or_else(|| probe.error.clone())
                    .unwrap_or_else(|| "未找到".into());
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .text_color(palette.bone)
                            .child(name),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(8.0))
                            .text_color(if probe.error.is_some() {
                                palette.accent
                            } else {
                                palette.green
                            })
                            .child(status),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .w(px(520.0))
            .max_h(relative(0.8))
            .flex_none()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface_card)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(38.0))
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .border_b_1()
                    .border_color(palette.seam_hi)
                    .child(
                        div()
                            .flex_1()
                            .font_family(FONT_SANS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(12.0))
                            .text_color(palette.text_primary)
                            .child("设置"),
                    )
                    .child(
                        div()
                            .id("close-settings")
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .hover(|el| el.bg(palette.hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::X)
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(SectionHeader::new("外观"))
                    .child(
                        SegmentedControl::new(
                            "theme-segment",
                            ["夜间", "白天"],
                            if cx.global::<VityoTheme>().mode() == ThemeMode::Dark {
                                0
                            } else {
                                1
                            },
                        )
                        .on_select(cx.listener(|this, ix, _, cx| {
                            this.set_theme_mode(
                                if *ix == 0 {
                                    ThemeMode::Dark
                                } else {
                                    ThemeMode::Light
                                },
                                cx,
                            )
                        })),
                    )
                    .child(Divider::horizontal())
                    .child(SectionHeader::new("本地智能体 (Virtual-Agent)"))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.0))
                            .text_color(
                                if self.va_status.contains("失败")
                                    || self.va_status.contains("未找到")
                                {
                                    palette.accent
                                } else {
                                    palette.green
                                },
                            )
                            .child(self.va_status.clone()),
                    )
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .text_size(px(10.0))
                            .text_color(palette.text_secondary)
                            .child(format!(
                                "已安装 Agent {} 个 · 注册 Profile {} 个",
                                self.va_catalog.installed_agent_count(),
                                self.va_catalog.profile_count()
                            )),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.0))
                            .text_color(palette.text_primary)
                            .child(format!("当前选择: {selection_summary}")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(agent_status_badge(&self.agent_snapshot.mode, cx))
                            .child(
                                Button::new("refresh-va-catalog", "刷新目录")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_virtual_agent_catalog(cx)
                                    })),
                            )
                            .child(
                                Button::new("agent-reconnect", "重连")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.reconnect_agent(cx)),
                                    ),
                            )
                            .child(
                                Button::new("agent-disconnect", "断开")
                                    .variant(ButtonVariant::Danger)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.agent_generation =
                                            this.agent_generation.saturating_add(1);
                                        this.agent_streaming = false;
                                        let _ = this.agent.commands.send(AgentCommand::Disconnect);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(Divider::horizontal())
                    .child(SectionHeader::new("工具链"))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.0))
                            .text_color(palette.silk)
                            .child(self.lsp_status.clone()),
                    )
                    .child(self.lsp_input.clone())
                    .child(
                        Button::new("browse-lsp", "浏览…")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.browse_binary(ToolchainKind::StyioLspd, cx)
                            })),
                    )
                    .child(self.pafio_input.clone())
                    .child(
                        Button::new("browse-pafio", "浏览 pafio…")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.browse_binary(ToolchainKind::Pafio, cx)
                            })),
                    )
                    .child(self.styio_input.clone())
                    .child(
                        Button::new("browse-styio", "浏览 styio…")
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.browse_binary(ToolchainKind::Styio, cx)
                            })),
                    )
                    .children(probe_rows)
                    .child(
                        Button::new("save-toolchain", "保存并重新探测")
                            .variant(ButtonVariant::Primary)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.save_toolchain_settings(cx)),
                            ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.0))
                            .text_color(palette.silk_dim)
                            .child(self.toolchain_status.clone()),
                    )
                    .child(Divider::horizontal())
                    .child(SectionHeader::new("关于"))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .text_color(palette.silk)
                            .child("Vityo 0.2.0 · Native GPUI · Apache-2.0"),
                    ),
            )
    }

    fn agent_selector_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let selection = self.agent_selection.clone();
        let selected_agent_id = selection
            .as_ref()
            .map(|selection| selection.agent_id.clone())
            .or_else(|| self.va_catalog.agents.first().map(|agent| agent.id.clone()));
        let selected_agent = selected_agent_id
            .as_ref()
            .and_then(|id| self.va_catalog.agents.iter().find(|agent| agent.id == *id));
        let agent_rows: Vec<_> = self
            .va_catalog
            .agents
            .iter()
            .enumerate()
            .map(|(index, agent)| {
                let active = Some(agent.id.as_str()) == selected_agent_id.as_deref();
                let agent_id = agent.id.clone();
                let status = if agent.installed {
                    palette.green
                } else {
                    palette.text_muted
                };
                div()
                    .id(("va-agent-row", index))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        palette.surface_elevated
                    } else {
                        palette.surface_card
                    })
                    .hover(|el| el.bg(palette.hover))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(status))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_SANS)
                            .text_size(px(11.0))
                            .text_color(if agent.installed {
                                palette.text_primary
                            } else {
                                palette.text_muted
                            })
                            .child(agent.display_name.clone()),
                    )
                    .when(active, |el| {
                        el.child(Icon::new(IconName::Check).size(11.0).color(palette.accent))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose_catalog_agent(&agent_id, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let selected_model = selection.as_ref().map(|selection| selection.model.clone());
        let model_rows: Vec<_> = selected_agent
            .map(|agent| {
                agent
                    .models
                    .iter()
                    .enumerate()
                    .map(|(index, model)| {
                        let active = selected_model.as_deref() == Some(model.id.as_str());
                        let model_id = model.id.clone();
                        div()
                            .id(("va-model-row", index))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(if active {
                                palette.surface_elevated
                            } else {
                                palette.surface_card
                            })
                            .hover(|el| el.bg(palette.hover))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_SANS)
                                    .text_size(px(11.0))
                                    .text_color(palette.text_primary)
                                    .child(model.display_name.clone()),
                            )
                            .children(model.provider.clone().map(|provider| {
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(8.0))
                                    .text_color(palette.cyan)
                                    .child(provider)
                            }))
                            .when(active, |el| {
                                el.child(
                                    Icon::new(IconName::Check).size(11.0).color(palette.accent),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.choose_catalog_model(&model_id, cx);
                            }))
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let efforts = selected_agent
            .and_then(|agent| {
                let model = selection.as_ref().and_then(|selection| {
                    agent
                        .models
                        .iter()
                        .find(|model| model.id == selection.model)
                });
                model.map(|model| (model.efforts.clone(), model.supports_fast))
            })
            .unwrap_or_else(|| (vec!["Low".into(), "Medium".into(), "High".into()], false));
        let fast_enabled = efforts.1;
        let fast_on = selection.as_ref().is_some_and(|selection| selection.fast);
        div()
            .id("agent-selector-scrim")
            .absolute()
            .size_full()
            .bg(gpui::transparent_black())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.agent_selector_open = false;
                    cx.notify();
                }),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .right(px(16.0))
                    .bottom(px(74.0))
                    .w(px(440.0))
                    .h(px(320.0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, cx| cx.stop_propagation()),
                    )
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .on_pinch(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .id("agent-selector-panel")
                            .size_full()
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.surface_card)
                            .shadow_lg()
                            .overflow_hidden()
                            .flex()
                            .child(
                                div()
                                    .id("agent-selector-agents")
                                    .w(px(168.0))
                                    .h_full()
                                    .border_r_1()
                                    .border_color(palette.border)
                                    .overflow_y_scroll()
                                    .p(px(8.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    .child(SectionHeader::new("智能体"))
                                    .children(agent_rows),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .id("agent-selector-models")
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_y_scroll()
                                            .p(px(8.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(SectionHeader::new("模型"))
                                            .children(model_rows),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .border_t_1()
                                            .border_color(palette.border)
                                            .p(px(8.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(7.0))
                                            .child(
                                                EffortSlider::new(
                                                    "va-effort-slider",
                                                    efforts.0.clone(),
                                                    selection.as_ref().and_then(|selection| {
                                                        selection.effort.clone()
                                                    }),
                                                )
                                                .fast(fast_enabled, fast_on)
                                                .on_effort(cx.listener(
                                                    |this, click: &EffortClick, _, cx| {
                                                        this.choose_catalog_effort(
                                                            &click.effort,
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .on_fast(cx.listener(|this, _, _, cx| {
                                                    this.toggle_catalog_fast(cx);
                                                })),
                                            ),
                                    ),
                            ),
                    ),
            )
    }

    fn agent_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let va_ready = self.va_catalog.va_bin.is_some()
            && self.va_catalog.profile_count() > 0
            && self.agent_selection.is_some();
        let permission_rows: Vec<_> = self
            .agent_snapshot
            .permissions
            .iter()
            .enumerate()
            .map(|(permission_index, permission)| {
                let mut card = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(palette.accent)
                    .bg(palette.recess)
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(10.0))
                            .text_color(palette.bone)
                            .child(permission.title.clone()),
                    );
                let options: Vec<_> = permission
                    .options
                    .iter()
                    .enumerate()
                    .map(|(option_index, (option_id, label))| {
                        let request_id = permission.request_id.clone();
                        let option_id = option_id.clone();
                        Button::new(
                            ("permission-option", permission_index * 100 + option_index),
                            label.clone(),
                        )
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = this.agent.commands.send(AgentCommand::DecidePermission {
                                request_id: request_id.clone(),
                                option_id: option_id.clone(),
                            });
                            this.agent_snapshot
                                .permissions
                                .retain(|permission| permission.request_id != request_id);
                            cx.notify();
                        }))
                        .into_any_element()
                    })
                    .collect();
                card = card.child(div().flex().gap(px(6.0)).children(options));
                card.into_any_element()
            })
            .collect();
        let message_rows: Vec<_> = self
            .agent_snapshot
            .messages
            .iter()
            .rev()
            .take(100)
            .rev()
            .map(|message| {
                let is_user = matches!(message.role, vityo_core::agent::AgentRole::User);
                let is_receipt = matches!(message.role, vityo_core::agent::AgentRole::Receipt);
                let role = match message.role {
                    vityo_core::agent::AgentRole::User => "USER",
                    vityo_core::agent::AgentRole::Agent => "AGENT",
                    vityo_core::agent::AgentRole::Receipt => "RECEIPT",
                    vityo_core::agent::AgentRole::System => "SYSTEM",
                };
                div()
                    .flex()
                    .w_full()
                    .when(is_user, |el| el.justify_end())
                    .child(
                        div()
                            .max_w(px(286.0))
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(if is_user {
                                palette.accent_soft
                            } else {
                                palette.border
                            })
                            .bg(if is_user {
                                palette.accent_soft.opacity(0.16)
                            } else {
                                palette.surface_elevated
                            })
                            .px(px(9.0))
                            .py(px(7.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(7.0))
                                    .text_color(if message.demo {
                                        palette.text_muted
                                    } else if is_user {
                                        palette.accent
                                    } else {
                                        palette.text_muted
                                    })
                                    .child(if message.demo {
                                        format!("{role} · DEMO")
                                    } else {
                                        role.into()
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(if is_receipt { FONT_MONO } else { FONT_SANS })
                                    .text_size(px(if is_receipt { 9.0 } else { 11.0 }))
                                    .text_color(palette.text_primary)
                                    .child(message.text.clone()),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let selector_label = self
            .agent_selection
            .as_ref()
            .map(|selection| {
                let agent_name = self
                    .va_catalog
                    .agents
                    .iter()
                    .find(|agent| agent.id == selection.agent_id)
                    .map(|agent| agent.display_name.clone())
                    .unwrap_or_else(|| selection.agent_id.clone());
                let model_name = self
                    .va_catalog
                    .agents
                    .iter()
                    .find(|agent| agent.id == selection.agent_id)
                    .and_then(|agent| {
                        agent
                            .models
                            .iter()
                            .find(|model| model.id == selection.model)
                    })
                    .map(|model| model.display_name.clone())
                    .unwrap_or_else(|| selection.model.clone());
                format!(
                    "{} · {} · {}",
                    agent_name,
                    model_name,
                    selection.effort.as_deref().unwrap_or("默认")
                )
            })
            .unwrap_or_else(|| "选择本地 Agent".into());
        div()
            .absolute()
            .top(px(16.0))
            .right(px(16.0))
            .bottom(px(16.0))
            .w(px(340.0))
            .rounded(px(12.0))
            .bg(palette.surface_card)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(38.0))
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .gap(px(8.0))
                    .border_b_1()
                    .border_color(palette.seam_hi)
                    .child(Icon::new(IconName::Sparkle).size(14.0).color(palette.accent))
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(12.0))
                            .text_color(palette.bone)
                            .child("Agent"),
                    )
                    .child(agent_status_badge(&self.agent_snapshot.mode, cx))
                    .child(div().flex_1())
                    .when(!self.agent_snapshot.messages.is_empty(), |el| {
                        el.child(
                            Button::new("clear-agent", "清空")
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.agent_snapshot.messages.clear();
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("collapse-agent", "")
                            .icon(IconName::Minus)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.agent_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("agent-feed")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(permission_rows)
                    .children(message_rows)
                    .when(
                        self.agent_snapshot.messages.is_empty()
                            && self.agent_snapshot.permissions.is_empty()
                            && self.agent_snapshot.proposals.is_empty(),
                        |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(10.0))
                                    .py(px(34.0))
                                    .child(
                                        div()
                                            .font_family(FONT_SANS)
                                            .text_size(px(11.0))
                                            .text_color(palette.text_secondary)
                                            .child(if va_ready {
                                                "本地 Agent 已就绪，可直接描述你的数据流或代码变更"
                                            } else {
                                                "未找到可用本地 Agent Profile；请先使用 va init / va profile add 注册本地 Agent"
                                            }),
                                    )
                                    .when(!va_ready, |el| {
                                        el.child(
                                            Button::new("configure-model-empty", "查看本地 Agent 状态")
                                                .variant(ButtonVariant::Primary)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.settings_open = true;
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .p(px(8.0))
                    .border_t_1()
                    .border_color(palette.seam_hi)
                    .child(
                        div()
                            .id("agent-selector-trigger")
                            .h(px(28.0))
                            .w_full()
                            .px(px(9.0))
                            .rounded(px(7.0))
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.surface_elevated)
                            .cursor_pointer()
                            .hover(|el| el.bg(palette.hover))
                            .flex()
                            .items_center()
                            .font_family(FONT_SANS)
                            .text_size(px(10.0))
                            .text_color(palette.text_primary)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .child(selector_label),
                            )
                            .when(
                                self.agent_selection
                                    .as_ref()
                                    .is_some_and(|selection| selection.fast),
                                |el| {
                                    el.child(
                                        Icon::new(IconName::Lightning)
                                            .size(11.0)
                                            .color(palette.accent),
                                    )
                                },
                            )
                            .child(
                                Icon::new(IconName::CaretDown)
                                    .size(11.0)
                                    .color(palette.text_muted),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.agent_selector_open = !this.agent_selector_open;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().child(self.prompt_input.clone()))
                            .when(self.agent_streaming, |el| {
                                el.child(
                                    Button::new("cancel-agent", "停止")
                                        .icon(IconName::Stop)
                                        .variant(ButtonVariant::Danger)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cancel_agent_prompt(cx)
                                        })),
                                )
                            })
                            .when(!self.agent_streaming, |el| {
                                el.child(
                                    Button::new("send-agent", "发送")
                                        .icon(IconName::ArrowUp)
                                        .variant(ButtonVariant::Primary)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let text = this.prompt_input.read(cx).text().to_owned();
                                            this.send_agent_prompt(text, cx);
                                            this.prompt_input
                                                .update(cx, |input, cx| input.set_text("", window, cx));
                                        })),
                                )
                            }),
                    ),
            )
    }

    fn quick_palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette().clone();
        let rows: Vec<_> = self
            .quick_items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let label = item.label();
                let selected = index == self.quick_selected;
                div()
                    .id(("quick-match", index))
                    .h(px(30.0))
                    .flex()
                    .items_center()
                    .px(px(9.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if selected {
                        palette.surface_elevated
                    } else {
                        palette.surface_card
                    })
                    .hover(|el| el.bg(palette.hover))
                    .font_family(FONT_MONO)
                    .text_size(px(11.0))
                    .text_color(if selected {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.quick_selected = index;
                        this.execute_quick_selection(cx);
                    }))
                    .into_any_element()
            })
            .collect();
        div()
            .absolute()
            .size_full()
            .bg(palette.card_shadow.opacity(0.38))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.quick_open = false;
                    cx.notify();
                }),
            )
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_pinch(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(500.0))
                            .max_h(px(430.0))
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(palette.border)
                            .bg(palette.surface_card)
                            .shadow_lg()
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|_, _, _, cx| {
                                    cx.stop_propagation();
                                }),
                            )
                            .on_scroll(|_, _, cx| cx.stop_propagation())
                            .on_pinch(|_, _, cx| cx.stop_propagation())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().flex_1().child(self.quick_input.clone()))
                                    .child(
                                        div()
                                            .id("close-quick-open")
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .rounded(px(6.0))
                                            .cursor_pointer()
                                            .hover(|el| el.bg(palette.hover))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                Icon::new(IconName::X)
                                                    .size(12.0)
                                                    .color(palette.text_secondary),
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.quick_open = false;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .id("quick-results")
                                    .mt(px(8.0))
                                    .max_h(px(340.0))
                                    .overflow_y_scroll()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(rows),
                            ),
                    ),
            )
    }
}

fn agent_status_badge(mode: &Option<AgentLinkMode>, cx: &gpui::App) -> StatusBadge {
    match mode {
        Some(AgentLinkMode::Live) => StatusBadge::live(cx),
        Some(AgentLinkMode::Ready) => {
            StatusBadge::new("READY", cx.global::<VityoTheme>().palette().green)
        }
        Some(AgentLinkMode::Connecting) => StatusBadge::connecting(cx),
        Some(AgentLinkMode::Demo) => StatusBadge::demo(cx),
        Some(AgentLinkMode::Unconfigured) | None => {
            StatusBadge::new("未配置", cx.global::<VityoTheme>().palette().text_muted)
        }
        Some(AgentLinkMode::Failed(_)) => {
            StatusBadge::new("FAILED", cx.global::<VityoTheme>().palette().red)
        }
    }
}

impl gpui::Render for Workbench {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.quick_query_changed(cx);
        let palette = cx.global::<VityoTheme>().palette().clone();
        let scrim = palette.card_shadow.opacity(0.38);
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.canvas_bg)
            .text_color(palette.text_primary)
            .on_action(cx.listener(Self::quick_open))
            .on_action(cx.listener(Self::toggle_explorer))
            .on_action(cx.listener(Self::toggle_settings))
            .on_action(cx.listener(Self::close_overlay))
            .on_action(cx.listener(Self::toggle_theme_action))
            .on_action(cx.listener(Self::open_workspace_action))
            .on_action(cx.listener(|this, _: &ShowFlow, _, cx| this.set_mode(ViewMode::Flow, cx)))
            .on_action(cx.listener(|this, _: &ShowCode, _, cx| this.set_mode(ViewMode::Code, cx)))
            .on_key_down(cx.listener(Self::quick_key))
            .child(self.titlebar(cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.activity_rail(cx))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(self.stage(cx)),
                    )
                    .when(self.agent_open, |el| el.child(self.agent_rail(cx))),
            )
            .when(self.explorer_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .size_full()
                        .bg(gpui::transparent_black())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.explorer_open = false;
                                cx.notify();
                            }),
                        )
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .on_pinch(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .absolute()
                                .left(px(60.0))
                                .top(px(52.0))
                                .bottom(px(16.0))
                                .w(px(280.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|_, _, _, cx| {
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .on_pinch(|_, _, cx| cx.stop_propagation())
                                .child(self.explorer(cx)),
                        ),
                )
            })
            .when(self.settings_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .size_full()
                        .bg(scrim)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.settings_open = false;
                                cx.notify();
                            }),
                        )
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .on_pinch(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .absolute()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|_, _, _, cx| {
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .on_scroll(|_, _, cx| cx.stop_propagation())
                                        .on_pinch(|_, _, cx| cx.stop_propagation())
                                        .child(self.settings_drawer(cx)),
                                ),
                        ),
                )
            })
            .when(self.quick_open, |el| el.child(self.quick_palette(cx)))
            .when(self.agent_selector_open, |el| {
                el.child(self.agent_selector_popover(cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vityo_core::config::WorkspacePref;

    #[test]
    fn dismissing_overlays_closes_quick_settings_and_files() {
        let (mut quick, mut settings, mut files) = (true, true, true);
        dismiss_overlays(&mut quick, &mut settings, &mut files);
        assert!(!quick);
        assert!(!settings);
        assert!(!files);
    }

    #[test]
    fn tab_close_preserves_the_correct_active_index() {
        assert_eq!(active_index_after_close(2, 0, 2), 1);
        assert_eq!(active_index_after_close(2, 2, 2), 1);
        assert_eq!(active_index_after_close(1, 2, 3), 1);
        assert_eq!(active_index_after_close(0, 1, 2), 0);
    }

    #[test]
    fn attached_roots_are_unique_and_persisted_in_workspace_preferences() {
        let mut pref = WorkspacePref::default();
        let root = PathBuf::from("/tmp/vityo-multi-root-test");
        assert!(attach_root_to_pref(&mut pref, root.clone()));
        assert!(!attach_root_to_pref(&mut pref, root.clone()));
        assert_eq!(pref.attached_roots, vec![root]);
        let encoded = serde_json::to_string(&pref).unwrap();
        let decoded: WorkspacePref = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.attached_roots, pref.attached_roots);
    }

    #[test]
    fn direct_file_buffers_open_and_save_outside_workspace_root() {
        let dir = std::env::temp_dir().join(format!("vityo-direct-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.styio");
        std::fs::write(&path, "a | b").unwrap();
        let mut buffer = DocumentBuffer::open_path(&path).unwrap();
        assert!(buffer.savable);
        assert!(!buffer.demo);
        buffer.apply_edit(0, 0, "// direct\n").unwrap();
        assert!(buffer.dirty);
        buffer.save_direct_path().unwrap();
        assert!(!buffer.dirty);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("// direct")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quick_file_collection_preserves_files_from_every_attached_root() {
        let base = std::env::temp_dir().join(format!("vityo-quick-{}", uuid::Uuid::new_v4()));
        let first = base.join("first");
        let second = base.join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        for index in 0..305 {
            std::fs::write(first.join(format!("f{index}.styio")), "pipeline p").unwrap();
        }
        std::fs::write(second.join("second.styio"), "pipeline p").unwrap();
        let files = collect_attached_files(&[first.clone(), second.clone()]);
        assert_eq!(
            files.iter().filter(|path| path.starts_with(&first)).count(),
            300
        );
        assert!(files.iter().any(|path| path.ends_with("second.styio")));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn directory_listing_reports_permission_or_io_error_honestly() {
        let missing = PathBuf::from("/definitely/missing/vityo-directory");
        let error = read_entries(&missing).unwrap_err();
        assert!(error.contains("无法读取目录"));
    }

    #[cfg(unix)]
    #[test]
    fn directory_listing_surfaces_permission_denied_tcc_guidance() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("vityo-denied-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let original = std::fs::metadata(&dir).unwrap().permissions();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        let error = read_entries(&dir).unwrap_err();
        std::fs::set_permissions(&dir, original).unwrap();
        let _ = std::fs::remove_dir_all(dir);
        assert!(error.contains("系统未授权访问此目录"));
        assert!(error.contains("隐私与安全性"));
    }
}
