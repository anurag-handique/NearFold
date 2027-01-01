//! `nearfold-speech-host`. Started by `nearfold_speech::Listener`; not meant to be run by hand.

// No console window on Windows.
#![windows_subsystem = "windows"]

mod host;

fn main() {
    host::run();
}
