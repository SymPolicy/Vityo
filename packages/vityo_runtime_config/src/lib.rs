//! Process-wide runtime configuration with atomic hot reloading.
//!
//! The singleton reads JSON from `VITYO_RUNTIME_CONFIG`, or from
//! `~/.vityo/runtime.json` when the variable is absent. Consumers receive an
//! immutable `Arc` snapshot; an operation checks the bounded input once and
//! atomically replaces the snapshot only after the complete document parses
//! and validates. Invalid or unknown-key documents never replace the last
//! known-good snapshot.

use std::{
    cell::RefCell,
    fmt, fs,
    future::{Future, poll_fn},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, RwLock},
};

use serde::Deserialize;

const MAX_RUNTIME_CONFIG_BYTES: u64 = 64 * 1024;
const CONFIG_PATH_ENV: &str = "VITYO_RUNTIME_CONFIG";

static PROCESS_CONFIG: OnceLock<RuntimeConfigService> = OnceLock::new();

/// Returns the process-wide configuration service.
pub fn runtime_config_service() -> &'static RuntimeConfigService {
    PROCESS_CONFIG.get_or_init(|| RuntimeConfigService::from_path(default_config_path()))
}

/// Returns the current process-wide configuration snapshot.
///
/// The returned snapshot is immutable. A later call may return a newer
/// snapshot after the configuration file changes; existing snapshots remain
/// valid and unchanged.
pub fn runtime_config() -> Arc<RuntimeConfig> {
    ACTIVE
        .with(|slot| slot.borrow().clone())
        .unwrap_or_else(|| runtime_config_service().snapshot())
}

thread_local! {
    static ACTIVE: RefCell<Option<Arc<RuntimeConfig>>> = const { RefCell::new(None) };
}

/// Pins the policy of a synchronous operation, including nested service calls.
#[must_use]
pub struct Operation {
    previous: Option<Arc<RuntimeConfig>>,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Operation {
    pub fn begin() -> Self {
        Self::pin(runtime_config())
    }

    fn pin(snapshot: Arc<RuntimeConfig>) -> Self {
        Self {
            previous: ACTIVE.with(|slot| slot.replace(Some(snapshot))),
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        ACTIVE.with(|slot| slot.replace(self.previous.take()));
    }
}

/// Restores the task's snapshot only for the duration of each poll: another
/// operation on this executor thread must not inherit it while this task waits.
pub async fn in_operation<F: Future>(future: F) -> F::Output {
    let snapshot = runtime_config();
    let mut future = std::pin::pin!(future);
    poll_fn(|cx| {
        let _scope = Operation::pin(Arc::clone(&snapshot));
        future.as_mut().poll(cx)
    })
    .await
}

/// Resolves the configuration path for the current process.
pub fn default_config_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(CONFIG_PATH_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    {
        return std::path::absolute(path).ok();
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".vityo").join("runtime.json"))
}

/// One hot-reloading configuration service. Production code should use the
/// process singleton; tests may construct independent instances with explicit
/// paths.
pub struct RuntimeConfigService {
    path: Option<PathBuf>,
    state: RwLock<ConfigState>,
}

struct ConfigState {
    checked_file: Option<FileContents>,
    config: Arc<RuntimeConfig>,
    last_error: Option<String>,
}

#[derive(PartialEq, Eq)]
enum FileContents {
    Missing,
    Present(Vec<u8>),
}

impl RuntimeConfigService {
    /// Opens a service at an explicit path. The first snapshot performs the
    /// initial load, so construction itself cannot fail or panic.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self::from_path(Some(path.into()))
    }

    fn from_path(path: Option<PathBuf>) -> Self {
        Self {
            path,
            state: RwLock::new(ConfigState {
                checked_file: None,
                config: Arc::new(RuntimeConfig::default()),
                last_error: None,
            }),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Returns the current valid snapshot, reloading atomically when the file
    /// contents change. Parse and validation failures retain the previous
    /// valid snapshot and are available through [`Self::last_error`].
    pub fn snapshot(&self) -> Arc<RuntimeConfig> {
        let mut state = self
            .state
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let candidate = self.read_contents().and_then(|contents| {
            if state.checked_file.as_ref() == Some(&contents) {
                return Ok(None);
            }
            let result = match &contents {
                FileContents::Missing => Ok(RuntimeConfig::default()),
                FileContents::Present(bytes) => serde_json::from_slice::<RuntimeConfig>(bytes)
                    .map_err(|error| RuntimeConfigError::Parse(error.line(), error.column()))
                    .and_then(|config| {
                        config.validate().map_err(RuntimeConfigError::Invalid)?;
                        Ok(config)
                    }),
            };
            state.checked_file = Some(contents);
            result.map(Some)
        });
        match candidate {
            Ok(None) => return Arc::clone(&state.config),
            Ok(Some(config)) => {
                state.config = Arc::new(config);
                state.last_error = None;
            }
            Err(error) => {
                let message = error.to_string();
                if state.last_error.as_ref() != Some(&message) {
                    eprintln!(
                        "warning: {message}; keeping the previous valid Vityo runtime configuration"
                    );
                    state.last_error = Some(message);
                }
                if matches!(
                    error,
                    RuntimeConfigError::Io(_) | RuntimeConfigError::Read(_)
                ) {
                    state.checked_file = None;
                }
            }
        }
        Arc::clone(&state.config)
    }

    /// The most recent non-secret parse or validation failure. The value never
    /// includes configuration file contents.
    pub fn last_error(&self) -> Option<String> {
        self.state
            .read()
            .ok()
            .and_then(|state| state.last_error.clone())
    }

    fn read_contents(&self) -> Result<FileContents, RuntimeConfigError> {
        let Some(path) = self.path() else {
            return Ok(FileContents::Missing);
        };
        let metadata = match fs::metadata(path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(FileContents::Missing);
            }
            Err(error) => return Err(RuntimeConfigError::Io(error)),
        };
        if !metadata.is_file() || metadata.len() > MAX_RUNTIME_CONFIG_BYTES {
            return Err(RuntimeConfigError::Read(
                "expected a regular file of at most 64 KiB",
            ));
        }
        let mut bytes = Vec::with_capacity(metadata.len() as usize);
        fs::File::open(path)
            .map_err(RuntimeConfigError::Io)?
            .take(MAX_RUNTIME_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(RuntimeConfigError::Io)?;
        if bytes.len() as u64 > MAX_RUNTIME_CONFIG_BYTES {
            return Err(RuntimeConfigError::Read(
                "runtime configuration exceeds 64 KiB",
            ));
        }
        Ok(FileContents::Present(bytes))
    }
}

#[derive(Debug)]
enum RuntimeConfigError {
    Read(&'static str),
    Io(std::io::Error),
    Parse(usize, usize),
    Invalid(&'static str),
}

impl fmt::Display for RuntimeConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "configuration file cannot be read: {error}"),
            Self::Parse(line, column) => write!(
                formatter,
                "configuration JSON is invalid at line {line}, column {column}"
            ),
            Self::Invalid(message) | Self::Read(message) => formatter.write_str(message),
        }
    }
}

pub fn validate_endpoint(endpoint: &str) -> Result<(), &'static str> {
    let rest = endpoint
        .strip_prefix("https://")
        .ok_or("endpoint must use https")?;
    if rest.is_empty() || rest.chars().any(char::is_whitespace) {
        return Err("endpoint host must not be empty");
    }
    if rest.contains('\\') || rest.contains('?') || rest.contains('#') {
        return Err("endpoint must not contain query or fragment");
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err("endpoint host must not be empty or contain user info");
    }
    if !valid_url_authority(authority) {
        return Err("endpoint host or port is invalid");
    }
    Ok(())
}

fn valid_url_authority(authority: &str) -> bool {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, suffix)) = rest.split_once(']') else {
            return false;
        };
        if host.is_empty() {
            return false;
        }
        if suffix.is_empty() {
            return true;
        }
        let Some(port) = suffix.strip_prefix(':') else {
            return false;
        };
        (host, port)
    } else {
        match authority.split(':').collect::<Vec<_>>().as_slice() {
            [host] => return !host.is_empty(),
            [host, port] => (*host, *port),
            _ => return false,
        }
    };
    !host.is_empty()
        && !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

macro_rules! require_positive {
    ($value:expr, $message:literal) => {
        if $value == 0 {
            return Err($message);
        }
    };
}

fn require_positive_sections(config: &RuntimeConfig) -> Result<(), &'static str> {
    let workspace = &config.ide.workspace;
    require_positive!(
        workspace.maximum_file_bytes,
        "ide.workspace.maximumFileBytes must be positive"
    );
    require_positive!(
        workspace.maximum_list_entries,
        "ide.workspace.maximumListEntries must be positive"
    );
    require_positive!(
        workspace.maximum_watch_events,
        "ide.workspace.maximumWatchEvents must be positive"
    );
    require_positive!(
        workspace.maximum_indexed_files,
        "ide.workspace.maximumIndexedFiles must be positive"
    );
    require_positive!(
        workspace.maximum_indexed_text_bytes,
        "ide.workspace.maximumIndexedTextBytes must be positive"
    );
    require_positive!(
        workspace.search_query_maximum_bytes,
        "ide.workspace.searchQueryMaximumBytes must be positive"
    );
    require_positive!(
        workspace.search_maximum_results,
        "ide.workspace.searchMaximumResults must be positive"
    );
    require_positive!(
        workspace.index_maximum_entries,
        "ide.workspace.indexMaximumEntries must be positive"
    );
    require_positive!(
        workspace.undo_maximum_states,
        "ide.workspace.undoMaximumStates must be positive"
    );
    require_positive!(
        workspace.recent_workspace_maximum,
        "ide.workspace.recentWorkspaceMaximum must be positive"
    );
    require_positive!(
        workspace.maximum_identifier_bytes,
        "ide.workspace.maximumIdentifierBytes must be positive"
    );

    let runtime = &config.ide.runtime;
    require_positive!(
        runtime.event_journal_capacity,
        "ide.runtime.eventJournalCapacity must be positive"
    );
    require_positive!(
        runtime.maximum_jobs,
        "ide.runtime.maximumJobs must be positive"
    );
    require_positive!(
        runtime.maximum_job_output_bytes,
        "ide.runtime.maximumJobOutputBytes must be positive"
    );
    require_positive!(
        runtime.maximum_pty_sessions,
        "ide.runtime.maximumPtySessions must be positive"
    );
    require_positive!(
        runtime.maximum_pty_output_bytes,
        "ide.runtime.maximumPtyOutputBytes must be positive"
    );
    require_positive!(
        runtime.maximum_tasks,
        "ide.runtime.maximumTasks must be positive"
    );
    require_positive!(
        runtime.maximum_task_output_bytes,
        "ide.runtime.maximumTaskOutputBytes must be positive"
    );
    require_positive!(
        runtime.maximum_protocol_processes,
        "ide.runtime.maximumProtocolProcesses must be positive"
    );
    require_positive!(
        runtime.maximum_protocol_process_buffered_bytes,
        "ide.runtime.maximumProtocolProcessBufferedBytes must be positive"
    );
    require_positive!(
        runtime.io_chunk_bytes,
        "ide.runtime.ioChunkBytes must be positive"
    );
    require_positive!(
        runtime.maximum_stream_drain_bytes,
        "ide.runtime.maximumStreamDrainBytes must be positive"
    );
    require_positive!(
        runtime.maximum_process_write_bytes,
        "ide.runtime.maximumProcessWriteBytes must be positive"
    );
    require_positive!(
        runtime.maximum_process_arguments,
        "ide.runtime.maximumProcessArguments must be positive"
    );
    require_positive!(
        runtime.maximum_identifier_bytes,
        "ide.runtime.maximumIdentifierBytes must be positive"
    );
    require_positive!(
        runtime.maximum_environment_key_bytes,
        "ide.runtime.maximumEnvironmentKeyBytes must be positive"
    );

    let agent_host = &config.ide.agent_host;
    require_positive!(
        agent_host.maximum_processes,
        "ide.agentHost.maximumProcesses must be positive"
    );
    require_positive!(
        agent_host.maximum_buffered_bytes,
        "ide.agentHost.maximumBufferedBytes must be positive"
    );
    require_positive!(
        agent_host.maximum_message_bytes,
        "ide.agentHost.maximumMessageBytes must be positive"
    );
    require_positive!(
        agent_host.events_per_session,
        "ide.agentHost.eventsPerSession must be positive"
    );
    require_positive!(
        agent_host.client_operations_per_session,
        "ide.agentHost.clientOperationsPerSession must be positive"
    );
    require_positive!(
        agent_host.completed_client_operations,
        "ide.agentHost.completedClientOperations must be positive"
    );
    require_positive!(
        agent_host.poll_batch_messages,
        "ide.agentHost.pollBatchMessages must be positive"
    );
    require_positive!(
        agent_host.request_poll_interval_ms,
        "ide.agentHost.requestPollIntervalMs must be positive"
    );
    require_positive!(
        agent_host.terminal_wait_poll_interval_ms,
        "ide.agentHost.terminalWaitPollIntervalMs must be positive"
    );
    require_positive!(
        agent_host.maximum_agent_messages,
        "ide.agentHost.maximumAgentMessages must be positive"
    );
    require_positive!(
        agent_host.maximum_terminal_sessions,
        "ide.agentHost.maximumTerminalSessions must be positive"
    );
    require_positive!(
        agent_host.maximum_terminal_output_bytes,
        "ide.agentHost.maximumTerminalOutputBytes must be positive"
    );
    require_positive!(
        agent_host.default_terminal_output_limit_bytes,
        "ide.agentHost.defaultTerminalOutputLimitBytes must be positive"
    );
    require_positive!(
        agent_host.maximum_terminal_output_limit_bytes,
        "ide.agentHost.maximumTerminalOutputLimitBytes must be positive"
    );
    require_positive!(
        agent_host.terminal_drain_bytes,
        "ide.agentHost.terminalDrainBytes must be positive"
    );
    require_positive!(
        agent_host.terminal_default_rows,
        "ide.agentHost.terminalDefaultRows must be positive"
    );
    require_positive!(
        agent_host.terminal_default_cols,
        "ide.agentHost.terminalDefaultCols must be positive"
    );
    require_positive!(
        agent_host.maximum_prompt_bytes,
        "ide.agentHost.maximumPromptBytes must be positive"
    );
    require_positive!(
        agent_host.maximum_workspace_path_bytes,
        "ide.agentHost.maximumWorkspacePathBytes must be positive"
    );
    if agent_host.default_terminal_output_limit_bytes
        > agent_host.maximum_terminal_output_limit_bytes
    {
        return Err("ide.agentHost default terminal output limit exceeds its maximum");
    }

    let toolchain = &config.ide.toolchain;
    require_positive!(
        toolchain.probe_output_bytes,
        "ide.toolchain.probeOutputBytes must be positive"
    );
    require_positive!(
        toolchain.probe_read_chunk_bytes,
        "ide.toolchain.probeReadChunkBytes must be positive"
    );
    require_positive!(
        toolchain.execution_poll_interval_ms,
        "ide.toolchain.executionPollIntervalMs must be positive"
    );

    let language = &config.ide.language;
    require_positive!(
        language.jsonrpc_header_bytes,
        "ide.language.jsonrpcHeaderBytes must be positive"
    );
    require_positive!(
        language.jsonrpc_frame_bytes,
        "ide.language.jsonrpcFrameBytes must be positive"
    );

    let kernel = &config.ide.kernel;
    require_positive!(
        kernel.busy_timeout_ms,
        "ide.kernel.busyTimeoutMs must be positive"
    );
    require_positive!(
        kernel.maximum_transaction_id_bytes,
        "ide.kernel.maximumTransactionIdBytes must be positive"
    );
    require_positive!(
        kernel.maximum_workspace_id_bytes,
        "ide.kernel.maximumWorkspaceIdBytes must be positive"
    );
    require_positive!(
        kernel.maximum_document_id_bytes,
        "ide.kernel.maximumDocumentIdBytes must be positive"
    );
    require_positive!(
        kernel.maximum_inserted_text_bytes,
        "ide.kernel.maximumInsertedTextBytes must be positive"
    );
    require_positive!(
        kernel.maximum_buffer_bytes,
        "ide.kernel.maximumBufferBytes must be positive"
    );

    let ui = &config.ide.ui;
    require_positive!(
        ui.quick_open_results,
        "ide.ui.quickOpenResults must be positive"
    );
    require_positive!(
        ui.agent_poll_interval_ms,
        "ide.ui.agentPollIntervalMs must be positive"
    );

    let model = &config.ide.model_defaults;
    require_positive!(
        model.context_tokens,
        "ide.modelDefaults.contextTokens must be positive"
    );
    require_positive!(
        model.max_concurrency,
        "ide.modelDefaults.maxConcurrency must be positive"
    );
    if model.endpoint_base.trim().is_empty()
        || validate_endpoint(&model.endpoint_base).is_err()
        || model.default_model.trim().is_empty()
        || !model.candidates.contains(&model.default_model)
        || model.candidates.iter().any(|name| name.trim().is_empty())
        || model.output_tokens == Some(0)
        || model
            .output_tokens
            .is_some_and(|output| output > model.context_tokens)
    {
        return Err("ide.modelDefaults contains an invalid endpoint, model, or token limit");
    }
    if config.coding_agent.provider.provider_config_bytes == u64::MAX {
        return Err("provider configuration size exceeds the addressable range");
    }
    if config
        .ide
        .paths
        .workbench_directory
        .as_deref()
        .is_some_and(str::is_empty)
    {
        return Err("ide.paths.workbenchDirectory must not be empty");
    }

    let sessions = &config.coding_agent.sessions;
    require_positive!(
        sessions.maximum_recovery_events,
        "codingAgent.sessions.maximumRecoveryEvents must be positive"
    );
    require_positive!(
        sessions.event_page_size,
        "codingAgent.sessions.eventPageSize must be positive"
    );
    require_positive!(
        sessions.maximum_effect_receipts,
        "codingAgent.sessions.maximumEffectReceipts must be positive"
    );
    require_positive!(
        sessions.maximum_hot_events,
        "codingAgent.sessions.maximumHotEvents must be positive"
    );
    require_positive!(
        sessions.maximum_event_bytes,
        "codingAgent.sessions.maximumEventBytes must be positive"
    );
    if sessions.default_directory.trim().is_empty() {
        return Err("codingAgent.sessions.defaultDirectory must not be empty");
    }

    let orchestration = &config.coding_agent.orchestration;
    require_positive!(
        orchestration.reserve_output_tokens,
        "codingAgent.orchestration.reserveOutputTokens must be positive"
    );
    require_positive!(
        orchestration.keep_recent_tokens,
        "codingAgent.orchestration.keepRecentTokens must be positive"
    );
    require_positive!(
        orchestration.summary_token_budget,
        "codingAgent.orchestration.summaryTokenBudget must be positive"
    );

    let operations = &config.coding_agent.operations;
    require_positive!(
        operations.maximum_snapshots,
        "codingAgent.operations.maximumSnapshots must be positive"
    );
    require_positive!(
        operations.maximum_tool_result_bytes,
        "codingAgent.operations.maximumToolResultBytes must be positive"
    );
    require_positive!(
        operations.maximum_permission_grants,
        "codingAgent.operations.maximumPermissionGrants must be positive"
    );
    require_positive!(
        operations.maximum_tool_in_flight,
        "codingAgent.operations.maximumToolInFlight must be positive"
    );
    require_positive!(
        operations.maximum_tool_receipt_entries,
        "codingAgent.operations.maximumToolReceiptEntries must be positive"
    );
    require_positive!(
        operations.maximum_tool_argument_bytes,
        "codingAgent.operations.maximumToolArgumentBytes must be positive"
    );

    require_positive!(
        config.coding_agent.terminal.maximum_result_bytes,
        "codingAgent.terminal.maximumResultBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.default_retry_after_ms,
        "codingAgent.provider.defaultRetryAfterMs must be positive"
    );
    require_positive!(
        config.coding_agent.provider.mcp_tool_result_bytes,
        "codingAgent.provider.mcpToolResultBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.provider_config_bytes,
        "codingAgent.provider.providerConfigBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_context_tokens,
        "codingAgent.provider.maxContextTokens must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_buffered_output_bytes,
        "codingAgent.provider.maxBufferedOutputBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_tool_argument_bytes,
        "codingAgent.provider.maxToolArgumentBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_buffered_tool_bytes,
        "codingAgent.provider.maxBufferedToolBytes must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_pending_tool_calls,
        "codingAgent.provider.maxPendingToolCalls must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_tool_calls,
        "codingAgent.provider.maxToolCalls must be positive"
    );
    require_positive!(
        config.coding_agent.provider.max_tool_schema_bytes,
        "codingAgent.provider.maxToolSchemaBytes must be positive"
    );

    let protocol = &config.coding_agent.protocol;
    require_positive!(
        protocol.maximum_message_bytes,
        "codingAgent.protocol.maximumMessageBytes must be positive"
    );
    require_positive!(
        protocol.maximum_proposal_resources,
        "codingAgent.protocol.maximumProposalResources must be positive"
    );
    require_positive!(
        protocol.maximum_proposal_edits,
        "codingAgent.protocol.maximumProposalEdits must be positive"
    );
    require_positive!(
        protocol.maximum_replacement_utf16_units,
        "codingAgent.protocol.maximumReplacementUtf16Units must be positive"
    );
    require_positive!(
        protocol.maximum_session_id_utf16_units,
        "codingAgent.protocol.maximumSessionIdUtf16Units must be positive"
    );
    require_positive!(
        protocol.maximum_resource_id_utf16_units,
        "codingAgent.protocol.maximumResourceIdUtf16Units must be positive"
    );
    Ok(())
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct RuntimeConfig {
    pub ide: IdeRuntimeSettings,
    pub coding_agent: CodingAgentRuntimeSettings,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            ide: IdeRuntimeSettings::default(),
            coding_agent: CodingAgentRuntimeSettings::default(),
        }
    }
}

impl RuntimeConfig {
    pub fn validate(&self) -> Result<(), &'static str> {
        require_positive_sections(self)
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeRuntimeSettings {
    pub workspace: IdeWorkspaceSettings,
    pub runtime: IdeProcessRuntimeSettings,
    pub agent_host: IdeAgentHostSettings,
    pub toolchain: IdeToolchainSettings,
    pub language: IdeLanguageSettings,
    pub kernel: IdeKernelSettings,
    pub ui: IdeUiSettings,
    pub model_defaults: IdeModelDefaults,
    pub paths: IdePathSettings,
}

impl Default for IdeRuntimeSettings {
    fn default() -> Self {
        Self {
            workspace: IdeWorkspaceSettings::default(),
            runtime: IdeProcessRuntimeSettings::default(),
            agent_host: IdeAgentHostSettings::default(),
            toolchain: IdeToolchainSettings::default(),
            language: IdeLanguageSettings::default(),
            kernel: IdeKernelSettings::default(),
            ui: IdeUiSettings::default(),
            model_defaults: IdeModelDefaults::default(),
            paths: IdePathSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeWorkspaceSettings {
    pub maximum_file_bytes: u64,
    pub maximum_list_entries: usize,
    pub maximum_watch_events: usize,
    pub maximum_indexed_files: usize,
    pub maximum_indexed_text_bytes: usize,
    pub search_query_maximum_bytes: usize,
    pub search_maximum_results: usize,
    pub index_maximum_entries: usize,
    pub index_maximum_depth: usize,
    pub undo_maximum_states: usize,
    pub recent_workspace_maximum: usize,
    pub maximum_identifier_bytes: usize,
    pub index_ignored_directories: Vec<String>,
}

impl Default for IdeWorkspaceSettings {
    fn default() -> Self {
        Self {
            maximum_file_bytes: 512 * 1024,
            maximum_list_entries: 50_000,
            maximum_watch_events: 1_024,
            maximum_indexed_files: 10_000,
            maximum_indexed_text_bytes: 32 * 1024 * 1024,
            search_query_maximum_bytes: 1_024,
            search_maximum_results: 1_000,
            index_maximum_entries: 5_000,
            index_maximum_depth: 10,
            undo_maximum_states: 100,
            recent_workspace_maximum: 12,
            maximum_identifier_bytes: 256,
            index_ignored_directories: [".git", "target", "node_modules", "build"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeProcessRuntimeSettings {
    pub event_journal_capacity: usize,
    pub maximum_jobs: usize,
    pub maximum_job_output_bytes: usize,
    pub maximum_pty_sessions: usize,
    pub maximum_pty_output_bytes: usize,
    pub maximum_tasks: usize,
    pub maximum_task_output_bytes: usize,
    pub maximum_protocol_processes: usize,
    pub maximum_protocol_process_buffered_bytes: usize,
    pub io_chunk_bytes: usize,
    pub maximum_stream_drain_bytes: usize,
    pub maximum_process_write_bytes: usize,
    pub maximum_process_arguments: usize,
    pub maximum_identifier_bytes: usize,
    pub maximum_environment_key_bytes: usize,
}

impl Default for IdeProcessRuntimeSettings {
    fn default() -> Self {
        Self {
            event_journal_capacity: 4_096,
            maximum_jobs: 128,
            maximum_job_output_bytes: 1024 * 1024,
            maximum_pty_sessions: 128,
            maximum_pty_output_bytes: 1024 * 1024,
            maximum_tasks: 128,
            maximum_task_output_bytes: 1024 * 1024,
            maximum_protocol_processes: 64,
            maximum_protocol_process_buffered_bytes: 8 * 1024 * 1024,
            io_chunk_bytes: 8 * 1024,
            maximum_stream_drain_bytes: 256 * 1024,
            maximum_process_write_bytes: 1024 * 1024,
            maximum_process_arguments: 256,
            maximum_identifier_bytes: 256,
            maximum_environment_key_bytes: 128,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeAgentHostSettings {
    pub maximum_processes: usize,
    pub maximum_buffered_bytes: usize,
    pub maximum_message_bytes: usize,
    pub events_per_session: usize,
    pub client_operations_per_session: usize,
    pub completed_client_operations: usize,
    pub poll_batch_messages: usize,
    pub request_poll_interval_ms: u64,
    pub terminal_wait_poll_interval_ms: u64,
    pub maximum_agent_messages: usize,
    pub maximum_terminal_sessions: usize,
    pub maximum_terminal_output_bytes: usize,
    pub default_terminal_output_limit_bytes: usize,
    pub maximum_terminal_output_limit_bytes: usize,
    pub terminal_drain_bytes: usize,
    pub terminal_default_rows: u16,
    pub terminal_default_cols: u16,
    pub maximum_prompt_bytes: usize,
    pub maximum_workspace_path_bytes: usize,
}

impl Default for IdeAgentHostSettings {
    fn default() -> Self {
        Self {
            maximum_processes: 64,
            maximum_buffered_bytes: 8 * 1024 * 1024,
            maximum_message_bytes: 1024 * 1024,
            events_per_session: 4_096,
            client_operations_per_session: 64,
            completed_client_operations: 256,
            poll_batch_messages: 128,
            request_poll_interval_ms: 5,
            terminal_wait_poll_interval_ms: 10,
            maximum_agent_messages: 1_000,
            maximum_terminal_sessions: 8,
            maximum_terminal_output_bytes: 512 * 1024,
            default_terminal_output_limit_bytes: 256 * 1024,
            maximum_terminal_output_limit_bytes: 512 * 1024,
            terminal_drain_bytes: 256 * 1024,
            terminal_default_rows: 24,
            terminal_default_cols: 80,
            maximum_prompt_bytes: 1024 * 1024,
            maximum_workspace_path_bytes: 32 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeToolchainSettings {
    pub probe_output_bytes: usize,
    pub probe_read_chunk_bytes: usize,
    pub execution_poll_interval_ms: u64,
}

impl Default for IdeToolchainSettings {
    fn default() -> Self {
        Self {
            probe_output_bytes: 16 * 1024,
            probe_read_chunk_bytes: 4 * 1024,
            execution_poll_interval_ms: 10,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeLanguageSettings {
    pub jsonrpc_header_bytes: usize,
    pub jsonrpc_frame_bytes: usize,
}

impl Default for IdeLanguageSettings {
    fn default() -> Self {
        Self {
            jsonrpc_header_bytes: 16 * 1024,
            jsonrpc_frame_bytes: 8 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeKernelSettings {
    pub busy_timeout_ms: u64,
    pub maximum_transaction_id_bytes: usize,
    pub maximum_workspace_id_bytes: usize,
    pub maximum_document_id_bytes: usize,
    pub maximum_inserted_text_bytes: usize,
    pub maximum_buffer_bytes: usize,
}

impl Default for IdeKernelSettings {
    fn default() -> Self {
        Self {
            busy_timeout_ms: 5_000,
            maximum_transaction_id_bytes: 128,
            maximum_workspace_id_bytes: 256,
            maximum_document_id_bytes: 4_096,
            maximum_inserted_text_bytes: 1024 * 1024,
            maximum_buffer_bytes: 8 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeUiSettings {
    pub quick_open_results: usize,
    pub agent_poll_interval_ms: u64,
}

impl Default for IdeUiSettings {
    fn default() -> Self {
        Self {
            quick_open_results: 16,
            agent_poll_interval_ms: 30,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdeModelDefaults {
    pub endpoint_base: String,
    pub candidates: Vec<String>,
    pub default_model: String,
    pub context_tokens: u32,
    pub output_tokens: Option<u32>,
    pub max_concurrency: usize,
}

impl Default for IdeModelDefaults {
    fn default() -> Self {
        Self {
            endpoint_base: "https://api.deepseek.com/v1".to_owned(),
            candidates: ["deepseek-flash", "deepseek-v4-pro"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            default_model: "deepseek-flash".to_owned(),
            context_tokens: 1_000_000,
            output_tokens: Some(32_768),
            max_concurrency: 4,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct IdePathSettings {
    pub workbench_directory: Option<String>,
}

impl Default for IdePathSettings {
    fn default() -> Self {
        Self {
            workbench_directory: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentRuntimeSettings {
    pub sessions: CodingAgentSessionSettings,
    pub orchestration: CodingAgentOrchestrationSettings,
    pub operations: CodingAgentOperationSettings,
    pub terminal: CodingAgentTerminalSettings,
    pub provider: CodingAgentProviderSettings,
    pub protocol: CodingAgentProtocolSettings,
}

impl Default for CodingAgentRuntimeSettings {
    fn default() -> Self {
        Self {
            sessions: CodingAgentSessionSettings::default(),
            orchestration: CodingAgentOrchestrationSettings::default(),
            operations: CodingAgentOperationSettings::default(),
            terminal: CodingAgentTerminalSettings::default(),
            provider: CodingAgentProviderSettings::default(),
            protocol: CodingAgentProtocolSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentSessionSettings {
    pub maximum_recovery_events: usize,
    pub event_page_size: usize,
    pub maximum_effect_receipts: usize,
    pub maximum_hot_events: usize,
    pub maximum_event_bytes: usize,
    pub default_directory: String,
}

impl Default for CodingAgentSessionSettings {
    fn default() -> Self {
        Self {
            maximum_recovery_events: 10_000,
            event_page_size: 256,
            maximum_effect_receipts: 4_096,
            maximum_hot_events: 256,
            maximum_event_bytes: 1_048_576,
            default_directory: "sessions".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentOrchestrationSettings {
    pub reserve_output_tokens: u32,
    pub keep_recent_tokens: u32,
    pub summary_token_budget: u32,
}

impl Default for CodingAgentOrchestrationSettings {
    fn default() -> Self {
        Self {
            reserve_output_tokens: 16_384,
            keep_recent_tokens: 20_000,
            summary_token_budget: 4_096,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentOperationSettings {
    pub maximum_snapshots: usize,
    pub maximum_tool_result_bytes: usize,
    pub maximum_permission_grants: usize,
    pub maximum_tool_in_flight: usize,
    pub maximum_tool_receipt_entries: usize,
    pub maximum_tool_argument_bytes: usize,
}

impl Default for CodingAgentOperationSettings {
    fn default() -> Self {
        Self {
            maximum_snapshots: 128,
            maximum_tool_result_bytes: 256 * 1024,
            maximum_permission_grants: 64,
            maximum_tool_in_flight: 8,
            maximum_tool_receipt_entries: 128,
            maximum_tool_argument_bytes: 256 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentTerminalSettings {
    pub maximum_result_bytes: usize,
}

impl Default for CodingAgentTerminalSettings {
    fn default() -> Self {
        Self {
            maximum_result_bytes: 256 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentProviderSettings {
    pub default_retry_after_ms: u64,
    pub mcp_tool_result_bytes: usize,
    pub provider_config_bytes: u64,
    pub max_context_tokens: u32,
    pub max_buffered_output_bytes: usize,
    pub max_tool_argument_bytes: usize,
    pub max_buffered_tool_bytes: usize,
    pub max_pending_tool_calls: usize,
    pub max_tool_calls: usize,
    pub max_tool_schema_bytes: usize,
}

impl Default for CodingAgentProviderSettings {
    fn default() -> Self {
        Self {
            default_retry_after_ms: 1_000,
            mcp_tool_result_bytes: 64 * 1024,
            provider_config_bytes: 64 * 1024,
            max_context_tokens: 65_536,
            max_buffered_output_bytes: 256 * 1024,
            max_tool_argument_bytes: 64 * 1024,
            max_buffered_tool_bytes: 256 * 1024,
            max_pending_tool_calls: 16,
            max_tool_calls: 64,
            max_tool_schema_bytes: 256 * 1024,
        }
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CodingAgentProtocolSettings {
    pub maximum_message_bytes: usize,
    pub maximum_proposal_resources: usize,
    pub maximum_proposal_edits: usize,
    pub maximum_replacement_utf16_units: usize,
    pub maximum_session_id_utf16_units: usize,
    pub maximum_resource_id_utf16_units: usize,
}

impl Default for CodingAgentProtocolSettings {
    fn default() -> Self {
        Self {
            maximum_message_bytes: 1024 * 1024,
            maximum_proposal_resources: 64,
            maximum_proposal_edits: 500,
            maximum_replacement_utf16_units: 200_000,
            maximum_session_id_utf16_units: 256,
            maximum_resource_id_utf16_units: 4096,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn test_path(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "vityo-runtime-config-test-{name}-{}",
            uuid_like_suffix()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory.join("runtime.json")
    }

    fn uuid_like_suffix() -> u128 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    fn rewrite(path: &Path, contents: &str) {
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let path = test_path("missing");
        let service = RuntimeConfigService::open(&path);
        let config = service.snapshot();
        assert_eq!(config, Arc::new(RuntimeConfig::default()));
        assert_eq!(service.last_error(), None);
    }

    #[test]
    fn example_matches_defaults() {
        let example: RuntimeConfig =
            serde_json::from_str(include_str!("../runtime.example.json")).unwrap();
        assert_eq!(example, RuntimeConfig::default());
        example.validate().unwrap();
    }

    #[test]
    fn poll_batch_uses_the_message_count_key() {
        let path = test_path("poll-batch");
        rewrite(&path, r#"{"ide":{"agentHost":{"pollBatchMessages":2}}}"#);
        let service = RuntimeConfigService::open(&path);
        let config = service.snapshot();
        assert_eq!(config.ide.agent_host.poll_batch_messages, 2);
        assert_eq!(service.last_error(), None);

        rewrite(&path, r#"{"ide":{"agentHost":{"pollBatchBytes":4}}}"#);
        assert!(Arc::ptr_eq(&config, &service.snapshot()));
        assert!(service.last_error().is_some());
    }

    #[test]
    fn omitted_fields_use_section_defaults() {
        let path = test_path("partial");
        rewrite(&path, r#"{"ide":{"workspace":{"maximumFileBytes":1024}}}"#);
        let service = RuntimeConfigService::open(&path);
        let config = service.snapshot();
        assert_eq!(config.ide.workspace.maximum_file_bytes, 1024);
        assert_eq!(config.ide.workspace.maximum_list_entries, 50_000);
        assert_eq!(config.coding_agent.sessions.event_page_size, 256);
        assert_eq!(service.last_error(), None);
    }

    #[test]
    fn valid_file_change_hot_reloads_without_restarting() {
        let path = test_path("hot");
        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":7}}}"#);
        let service = RuntimeConfigService::open(&path);
        let first = service.snapshot();
        assert_eq!(first.ide.ui.quick_open_results, 7);

        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":99}}}"#);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 99);
        assert_eq!(first.ide.ui.quick_open_results, 7);
        assert_eq!(service.last_error(), None);
    }

    #[test]
    fn unknown_key_is_rejected_and_preserves_last_known_good() {
        let path = test_path("unknown");
        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":7}}}"#);
        let service = RuntimeConfigService::open(&path);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 7);

        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResultz":3}}}"#);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 7);
        assert!(
            service
                .last_error()
                .is_some_and(|error| error.contains("invalid at line"))
        );
    }

    #[test]
    fn invalid_value_is_rejected_and_preserves_last_known_good() {
        let path = test_path("invalid");
        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":7}}}"#);
        let service = RuntimeConfigService::open(&path);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 7);

        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":0}}}"#);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 7);
        assert!(
            service
                .last_error()
                .is_some_and(|error| error.contains("quickOpenResults"))
        );
    }

    #[test]
    fn deleting_the_file_returns_to_default_snapshot() {
        let path = test_path("delete");
        rewrite(&path, r#"{"ide":{"ui":{"quickOpenResults":7}}}"#);
        let service = RuntimeConfigService::open(&path);
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 7);
        fs::remove_file(&path).unwrap();
        assert_eq!(service.snapshot().ide.ui.quick_open_results, 16);
        assert_eq!(service.last_error(), None);
    }
}
