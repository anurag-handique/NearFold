//! What differs between Windows and Linux. Both files offer the same.
//!
//! For the app:
//! - `hide_window`: no console window for a program that is started.
//! - `start`: starts the worker and returns the `Pipe` to its standard input.
//! - `read_only`: the same open file, without the right to change it.
//! - `Pipe::send` and `Pipe::send_file`: one message, the second together with an open file.
//!
//! For the worker:
//! - `close_inherited_files`: call it first, before this process opens anything itself.
//! - `no_crash_reports`: for this process, and as far as it can be passed on, for those it starts.
//! - `Input`: standard input, and the files that arrive with it.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
