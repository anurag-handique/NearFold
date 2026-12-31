use serde::Serialize;
use std::fmt;
use std::io;

pub type Result<T> = std::result::Result<T, Error>;

/// What went wrong, in a form the interface can act on. Listed in docs/CONTRACTS.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    NotFound,
    NotAllowed,
    PermissionDenied,
    Unavailable,
    AlreadyRunning,
    InvalidInput,
    NotOpenable,
    IndexDamaged,
    IndexTooNew,
    /// The window is locked. Nothing can be shown until the person unlocks it.
    Locked,
    Internal,
}

/// `message` is plain text for the person. It never holds file contents or a stack trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn damaged() -> Self {
        Self::new(
            ErrorCode::IndexDamaged,
            "The index is damaged. Your files are not affected. Rebuild the index to go on.",
        )
    }

    pub(crate) fn invalid(message: &str) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode as Sqlite;
        match error.sqlite_error_code() {
            Some(Sqlite::DatabaseCorrupt | Sqlite::NotADatabase) => Self::damaged(),
            Some(Sqlite::DiskFull) => Self::new(
                ErrorCode::Unavailable,
                "The drive that holds the index is full. Your files are not affected.",
            ),
            // On a drive with almost no space left, SQLite says one of these instead.
            Some(Sqlite::SystemIoFailure | Sqlite::CannotOpen) => Self::new(
                ErrorCode::Unavailable,
                "The drive that holds the index could not be used. It may be full. Your files are not affected.",
            ),
            Some(Sqlite::DatabaseBusy | Sqlite::DatabaseLocked) => {
                Self::new(ErrorCode::Unavailable, "The index is busy. Try again.")
            }
            // The SQLite code says what failed without naming any file.
            code => Self::new(
                ErrorCode::Internal,
                format!("The index could not be used ({code:?})."),
            ),
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        let code = match error.kind() {
            io::ErrorKind::NotFound => ErrorCode::NotFound,
            io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
            _ => ErrorCode::Unavailable,
        };
        Self::new(code, error.to_string())
    }
}
