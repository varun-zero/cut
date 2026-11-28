use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// 1-based source location in an original `.ts`/`.tsx`/`.js`/`.jsx` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceLocation {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}

/// Static or runtime warning emitted when a composition references non-deterministic APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeterminismWarning {
    pub location: SourceLocation,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Error)]
pub enum CompError {
    #[error("Transpile error at {location}: {message}")]
    Transpile {
        location: SourceLocation,
        message: String,
    },

    #[error("Module '{specifier}' imported from '{from_file}' could not be resolved.")]
    ModuleNotFound {
        specifier: String,
        from_file: String,
    },

    #[error("Circular module import detected: {cycle}")]
    CircularImport { cycle: String },

    #[error("Runtime error at {location}: {message}")]
    Runtime {
        location: SourceLocation,
        message: String,
    },

    #[error("delayRender handle {handle} ('{label}') timed out after {timeout_ms} ms.")]
    DelayRenderTimeout {
        handle: u64,
        label: String,
        timeout_ms: u64,
    },

    #[error("Render cancelled by composition: {reason}")]
    RenderCancelled { reason: String },

    #[error("Composition '{id}' was not registered.")]
    CompositionNotFound { id: String },

    #[error("Invalid math input: {0}")]
    InvalidMath(String),

    #[error("Layout computation failed: {0}")]
    Layout(String),

    #[error("Render error: {0}")]
    Render(String),

    #[error("Asset error for '{path}': {message}")]
    Asset { path: String, message: String },

    #[error("Props schema validation error at '{path}': {message}")]
    SchemaValidation { path: String, message: String },

    #[error("defaultProps source write-back error: {0}")]
    WriteBack(String),

    #[error("Hot-reload watcher error: {0}")]
    HotReload(String),
}
