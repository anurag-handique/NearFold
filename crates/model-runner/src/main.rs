//! `nearfold-model-host`. Started by `nearfold_model_runner::Runner`; not meant to be run by hand.

// No console window on Windows.
#![windows_subsystem = "windows"]

mod host;
mod http;

fn main() {
    // Linux starts this program a second time, to lock down llama-server further than itself.
    #[cfg(target_os = "linux")]
    {
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().is_some_and(|first| first == "launch") {
            nearfold_model_runner::platform::launch(arguments);
        }
    }
    host::run();
}
