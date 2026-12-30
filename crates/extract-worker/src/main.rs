//! The worker program. Started by `nearfold_extract_worker::Extractor`; not meant to be run by hand.

// No console window on Windows.
#![windows_subsystem = "windows"]

mod convert;
mod worker;

use std::alloc::System;

/// Refuses memory above the limit in the setup, which ends the worker and not the app.
#[global_allocator]
static MEMORY: cap::Cap<System> = cap::Cap::new(System, usize::MAX);

fn main() {
    worker::run(|bytes| MEMORY.set_limit(bytes).is_ok());
}
