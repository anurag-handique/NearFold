//! Nearfold core library.
//!
//! This crate must not depend on Tauri or on the interface, so it can be tested alone.
//! It reads names, sizes and dates. Contents are read only to find exact copies, when the person asks for
//! that, and the first few KiB to recognise the type of a file they select. It never changes what is in a
//! file. `organise` moves files to other folders, after the person approved each move; nothing else changes
//! where files are. The only files it writes are its own index, journal and log, in the data folder it is
//! given, and a file with settings where the person asks for one. When the person asks to
//! open a file, it checks the file and hands it to the system, which starts the usual app.

mod content;
mod copies;
mod db;
mod engine;
mod error;
mod index;
mod jobs;
mod log;
mod notices;
mod opening;
mod organise;
mod platform;
mod policy;
mod rebuild;
mod scanner;
mod search;
mod settings;
mod storage;
mod transfer;
mod types;

pub use engine::Engine;
pub use error::{Error, ErrorCode, Result};
pub use index::Index;
pub use notices::{Notice, Notify, show_notice};
pub use opening::{Launcher, SystemLauncher};
pub use policy::{ExclusionKind, SystemFolders};
pub use types::*;

/// The name shown to people. The one place in the Rust code where it is written.
pub const PRODUCT_NAME: &str = "Nearfold";
