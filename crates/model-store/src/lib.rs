//! Keeps the AI model files that the user already has on this PC (AI-01).
//!
//! 1. [`Store::examine`] shows the size, the licence, the destination and the free disk space. It
//!    changes nothing.
//! 2. [`Store::import`] copies the file, calculates its SHA-256 checksum and reads the copy back.
//! 3. [`Store::list`], [`Store::verify`] and [`Store::remove`] work on the store's own copies.
//!
//! The user's original is only ever read. A model appears in the store in one step, after every check,
//! so an import that is cancelled, fails or is cut off leaves no broken model behind.
//!
//! Model files are untrusted: only the GGUF header is read here, with limits, and nothing is run.
//! There is no network code. Errors and `Debug` output hold no paths, names or file contents.
//!
//! Everything here blocks, for minutes with a large file: call it away from the interface thread.

mod checksum;
mod error;
mod gguf;
mod record;
mod source;
mod store;

pub use checksum::Checksum;
pub use error::{Error, Result};
pub use gguf::Licence;
pub use record::{ChecksumStatus, Model};
pub use store::{
    Broken, Imported, Listing, Phase, Preview, Problem, Progress, RESERVE, Space, Store,
};
