//! One error type for the backend. Technical text lives here; user-facing wording is built
//! separately (see `engine::UserError`) so the UI never shows raw errors.

use std::io;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{context}: {source}")]
    Io { context: String, #[source] source: io::Error },
    #[error("configuration: {0}")]
    Config(String),
    #[error("{0}")]
    Validation(String),
    #[error("process: {0}")]
    Process(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("refused for safety: {0}")]
    Unsafe(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

pub trait IoContext<T> {
    fn ctx(self, context: impl Into<String>) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn ctx(self, context: impl Into<String>) -> Result<T> {
        self.map_err(|source| CoreError::Io { context: context.into(), source })
    }
}
