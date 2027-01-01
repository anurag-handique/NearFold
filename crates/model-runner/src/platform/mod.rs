//! What differs between Windows and Linux. Both files offer the same.
//!
//! For the app:
//! - `is_cloud_only`, `open_model` and `stamp`: for the check of the model file.
//! - `start`: starts the host with pipes, so that it and what it starts end with the [`Process`].
//!   [`Process`] ends them when dropped.
//!
//! For the host:
//! - `prepare_host`: call it first, before this process opens anything itself.
//! - `confine`: locks this process down, checks that it worked, and returns how to start llama-server.
//! - `confine_reading`: the same for a host that loads a library itself instead of starting llama-server.
//! - `nothing`: an empty input or output for llama-server.
//! - [`Address`]: where llama-server listens.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

use std::fs::File;

/// A host that is running.
pub struct Started {
    pub process: Process,
    pub input: File,
    pub output: File,
    /// Where llama-server may make its socket file. Linux only.
    pub folder: Option<String>,
}
