//! Encrypted copies of files that the person chose (ADV-05). The plan behind it is `research/vault/README.md`, the
//! format is in this crate's README.
//!
//! The rule that everything here follows: at every moment there is at least one complete, readable copy of each
//! file. This crate never removes an original. It writes only inside the vault's own folder, and into the folder
//! that is named when a copy is taken out, where it never replaces a file.
//!
//! No own cryptography: keys come from Argon2id, and everything is encrypted with XChaCha20-Poly1305.

mod files;
mod keys;
mod seal;
mod vault;

pub use keys::{Cost, MIN_LOCK_PASSWORD, MIN_PASSWORD, Secret};
pub use vault::{Item, Vault, is_vault, new_lock, opens};

use std::{fmt, io};

/// Why something did not work. Never holds a name, a password or file contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Neither the password nor the recovery key, or somebody changed the header.
    WrongSecret,
    /// Shorter than [`MIN_PASSWORD`] letters, or [`MIN_LOCK_PASSWORD`] for a lock screen, or far too long.
    WeakPassword,
    NotAVault,
    /// Made by a newer version of Nearfold.
    TooNew,
    /// Changed, cut short or swapped.
    Damaged,
    NotFound,
    /// Another program, or another window of this one, has it open.
    InUse,
    /// The original was changed while it was read.
    Changed,
    Cancelled,
    DiskFull,
    /// There is already something where the vault should be made.
    Taken,
    File(io::ErrorKind),
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for Problem {}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            io::ErrorKind::NotFound => Self::NotFound,
            kind => Self::File(kind),
        }
    }
}

pub type Result<T> = std::result::Result<T, Problem>;

/// Tests stop the program in the middle of its work here, as a power cut would.
#[doc(hidden)]
#[cfg(debug_assertions)]
pub static STOP_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn step() {
    #[cfg(debug_assertions)]
    {
        use std::sync::atomic::Ordering;
        let left = STOP_AT.load(Ordering::Relaxed);
        if left > 0 {
            STOP_AT.store(left - 1, Ordering::Relaxed);
            if left == 1 {
                std::process::abort();
            }
        }
    }
}
