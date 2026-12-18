use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum XCleanerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerdeJson(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("Blocked by safety guard: {path:?} ({reason})")]
    SafetyViolation { path: PathBuf, reason: String },

    #[error("Privileged operation rejected: {0}")]
    PrivilegedRejected(String),

    #[error("External command failed: {0}")]
    CommandFailed(String),

    #[error("Trash error: {0}")]
    Trash(String),
}

pub type Result<T> = std::result::Result<T, XCleanerError>;
