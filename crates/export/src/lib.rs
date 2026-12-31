//! "Export my data": what Nearfold holds about the person's files, in one ZIP file of plain text that any
//! program can read. It reads the index and writes one new file. It opens none of the person's documents.

mod data;
mod save;
mod time;

pub use data::{Choices, Counts, export};
pub use save::{Overwrite, save_file};
pub use time::utc;

#[derive(Debug)]
pub enum Error {
    /// There is a file at that place already. Ask the person, then call again with `Overwrite::Replace`.
    Exists,
    /// The place was refused; the text says why.
    Refused(&'static str),
    /// Nothing was chosen to export.
    Nothing,
    Cancelled,
    Database(rusqlite::Error),
    /// The file could not be written there.
    Write(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists => f.write_str("There is a file with that name already."),
            Self::Refused(why) => f.write_str(why),
            Self::Nothing => f.write_str("Choose what to include."),
            Self::Cancelled => f.write_str("The export was cancelled."),
            Self::Database(_) => f.write_str("The index could not be read."),
            Self::Write(_) => {
                f.write_str("The file could not be saved there. Choose another place.")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            Self::Write(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Write(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
