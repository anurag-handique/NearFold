use rusqlite::ErrorCode;
use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// Why something was not done. The stored vectors are then as they were before the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Error {
    /// The vector does not have the size of this index, or the size asked for is not possible.
    WrongSize,
    /// The vector holds "not a number" or an infinite value.
    NotFinite,
    /// Every value of the vector is zero, so it points nowhere and is close to nothing.
    Empty,
    /// More results were asked for than [`crate::MAX_RESULTS`].
    TooMany,
    /// The stored vectors were made by another model or in another size. They cannot be compared.
    OtherModel,
    /// There is no vector index in this database yet.
    NotCreated,
    Cancelled,
    /// Another connection is writing.
    Busy,
    DiskFull,
    Damaged,
    /// The database reported another error.
    Failed,
}

impl Error {
    /// A fixed code for the log. Never holds a path, a value or text from a document.
    pub fn code(self) -> &'static str {
        match self {
            Self::WrongSize => "wrong_size",
            Self::NotFinite => "not_finite",
            Self::Empty => "empty",
            Self::TooMany => "too_many",
            Self::OtherModel => "other_model",
            Self::NotCreated => "not_created",
            Self::Cancelled => "cancelled",
            Self::Busy => "busy",
            Self::DiskFull => "disk_full",
            Self::Damaged => "damaged",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::Damaged,
            Some(ErrorCode::DiskFull) => Self::DiskFull,
            _ => Self::Failed,
        }
    }
}
