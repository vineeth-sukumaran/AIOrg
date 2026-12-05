use serde::Serialize;

pub type Result<T> = std::result::Result<T, EngineError>;

/// Every failure the engine reports to its caller.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("could not read or write local data: {0}")]
    Io(#[from] std::io::Error),

    #[error("local data is not valid: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{tool} is not installed or not on the PATH")]
    ToolMissing { tool: String },

    #[error("{tool} has no connector yet")]
    NoConnector { tool: String },

    #[error("{tool} did not finish within {seconds} seconds")]
    Timeout { tool: String, seconds: u64 },

    #[error("{tool} failed: {message}")]
    ToolFailed { tool: String, message: String },

    #[error("could not understand the output of {tool}: {message}")]
    BadOutput { tool: String, message: String },

    #[error("setup is not finished: {0}")]
    SetupIncomplete(String),

    #[error("not allowed: {0}")]
    Rule(String),

    #[error("not found: {0}")]
    NotFound(String),
}

// Tauri commands return errors as plain strings to the UI.
impl Serialize for EngineError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
