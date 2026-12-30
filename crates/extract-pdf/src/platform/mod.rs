//! What differs between Windows and Linux. Both files offer the same functions:
//!
//! - `hide_window`: no console window for a program that is started.
//! - `no_crash_reports`: for this process and for Tesseract at the given path.
//! - `confine`: limits on a program that was just started, for as long as the result is kept.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
