pub mod agent;
pub mod config;
pub mod flow;
pub mod language;
pub mod lexer;
pub mod toolchain;
pub mod virtual_agent;
pub mod workspace;

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("workspace error: {0:?}")]
    Workspace(vityo_workspace::WorkspaceError),
    #[error("file service error: {0:?}")]
    FileService(vityo_workspace::FileServiceError),
    #[error("invalid configuration: {0}")]
    InvalidConfig(&'static str),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("workspace is not open")]
    WorkspaceMissing,
    #[error("document revision conflict for {path}: expected {expected}, actual {actual}")]
    RevisionConflict {
        path: PathBuf,
        expected: u64,
        actual: u64,
    },
    #[error("toolchain probe failed: {0}")]
    ToolchainProbe(String),
    #[error("language service unavailable: {0}")]
    LanguageUnavailable(String),
    #[error("agent error: {0}")]
    Agent(String),
    #[error("operation requires a live agent session")]
    AgentUnavailable,
}

impl From<vityo_workspace::WorkspaceError> for CoreError {
    fn from(error: vityo_workspace::WorkspaceError) -> Self {
        Self::Workspace(error)
    }
}

impl From<vityo_workspace::FileServiceError> for CoreError {
    fn from(error: vityo_workspace::FileServiceError) -> Self {
        Self::FileService(error)
    }
}
