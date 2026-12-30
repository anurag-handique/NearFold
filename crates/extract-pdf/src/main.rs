//! The worker program. Started by `nearfold_extract_pdf::extract`; not meant to be run by hand.

// No console window on Windows.
#![windows_subsystem = "windows"]

use std::alloc::System;

/// Refuses memory above the limit in the request, which ends the worker and not the app.
#[global_allocator]
static MEMORY: cap::Cap<System> = cap::Cap::new(System, usize::MAX);

fn main() {
    nearfold_extract_pdf::run_worker(|bytes| MEMORY.set_limit(bytes).is_ok());
}
