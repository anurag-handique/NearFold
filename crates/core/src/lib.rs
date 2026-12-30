//! Nearfold core library.
//!
//! This crate must not depend on Tauri or on the interface, so it can be tested alone.
//! It reads names, sizes and dates. It never opens a file and never changes one: the only files it
//! writes are its own index and log, in the data folder it is given.

mod db;
mod engine;
mod error;
mod index;
mod log;
mod platform;
mod policy;
mod scanner;
mod search;
mod settings;
mod types;

pub use engine::Engine;
pub use error::{Error, ErrorCode, Result};
pub use index::Index;
pub use policy::{ExclusionKind, SystemFolders};
pub use types::*;

/// The name shown to people. The one place in the Rust code where it is written.
pub const PRODUCT_NAME: &str = "Nearfold";
