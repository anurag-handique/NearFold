//! What uses space, how that changed, and what may be worth a look. Everything comes from the index that
//! the scan made. No file of the person is opened, and nothing here can move or delete one.

mod category;
pub mod cleanup;
pub mod history;
pub mod map;
mod roots;
pub mod treemap;

pub use category::Category;

#[derive(Debug)]
pub enum Error {
    /// The index or the history file could not be read or written.
    Database(rusqlite::Error),
    /// The folder is no longer in the index.
    NotFound,
    /// The history was written by a newer version of the app. It is left as it is.
    NewerHistory,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(_) => f.write_str("The storage information could not be read."),
            Self::NotFound => f.write_str("That folder is no longer in the index."),
            Self::NewerHistory => {
                f.write_str("The storage history was made by a newer version of Nearfold.")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) const DAY_NS: i64 = 86_400 * 1_000_000_000;
