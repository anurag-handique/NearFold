//! Turns speech into text on this PC (VOI-02), in English or Hindi.
//!
//! ```text
//! app: Listener --pipes--> nearfold-speech-host, locked down --loads--> sherpa-onnx, ONNX Runtime
//! ```
//!
//! The model files and the libraries that read them come from outside, so they run only in
//! `nearfold-speech-host`. Before it loads anything, it is locked down with the same means as the program for
//! answers (see `nearfold-model-runner`): no network at all, no files but the libraries and the one model, a
//! limit on memory, and it ends with the app. If that cannot be set up, nothing is loaded.
//!
//! The same host also reads the sound out of recordings and videos (DOC-11, [`sound`]). It never gets the file or
//! its name: it asks for bytes, and the app hands them over through the pipe.
//!
//! A [`Listener`] starts only with files whose size and SHA-256 are on the shipped list ([`MODELS`]). Sound goes
//! in through a pipe and text comes back. Neither is written to a file or a log, here or in the host, and
//! `Debug` output holds only sizes.

pub mod level;
pub mod library;
mod listener;
mod models;
pub mod sound;
#[doc(hidden)]
pub mod wire;

pub use listener::{Heard, Limits, Listener, Programs, Transcript};
pub use models::{MODELS, Model, ModelFile, checked};
pub use nearfold_model_runner::Failure;

/// The only version of sherpa-onnx that is loaded, because the shapes in [`library`] are those of this one.
pub const VERSION: &str = "2.0.4";
/// The most sound for one call of [`Listener::hear`].
pub const LONGEST_SECONDS: usize = 120;
/// The most sound of one recording or video. The rest is left out, and the transcript says so.
pub const LONGEST_RECORDING_SECONDS: u64 = 10 * 3600;
/// What finds the parts with speech. It lies next to the libraries.
pub const SPEECH_FINDER: &str = "silero_vad_v5.onnx";
