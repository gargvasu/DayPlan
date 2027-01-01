/// Domain errors. Messages never contain task titles or notes.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CoreError {
    /// Input failed validation.
    #[error("invalid input: {0}")]
    Validation(&'static str),
    /// No such task.
    #[error("task not found")]
    NotFound,
    /// The task's state does not allow the command.
    #[error("invalid state: {0}")]
    InvalidState(&'static str),
    /// A task with that id exists with different content.
    #[error("a different task with this id already exists")]
    Conflict,
    /// A hard limit was reached.
    #[error("limit exceeded: {0}")]
    LimitExceeded(&'static str),
    /// The stored document was written by a newer version of DayPlan.
    #[error("unsupported schema version {0}")]
    UnsupportedVersion(u32),
    /// The stored document is internally inconsistent.
    #[error("corrupt document: {0}")]
    Corrupt(&'static str),
}
