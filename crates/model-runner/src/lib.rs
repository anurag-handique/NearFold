//! Runs an AI model with llama.cpp in a separate, locked-down process (AI-02).
//!
//! ```text
//! app: Runner --pipes--> nearfold-model-host --local connection, access key--> llama-server
//!                        `------------------- locked down together ----------------------'
//! ```
//!
//! It does one of two things, depending on the model: write answers ([`Runner::ask`]), or turn texts into
//! vectors for search by meaning ([`Runner::vectors`]).
//!
//! A [`Runner`] opens only model files whose SHA-256 is on the shipped list ([`TRUSTED`]). It starts
//! `nearfold-model-host`, built by this crate, which locks itself down and then starts llama-server
//! inside. The app itself opens no connection: questions and answers go through pipes, and only the
//! host talks to llama-server. A crash or a stall costs one answer; the next question starts anew.
//!
//! | | Linux | Windows |
//! |---|---|---|
//! | Internet | No network socket can be made (seccomp) | Blocked by an AppContainer without network rights |
//! | Connection | A socket file in a folder that only this user can open | `127.0.0.1`, which only programs in the same AppContainer can reach |
//! | Files | Landlock: the model, llama.cpp's folder and system files, for reading | AppContainer: the same, and what Windows opens to all such apps |
//! | Memory | `RLIMIT_DATA` for llama-server | Job object, for each of the two processes |
//! | Ends with the app | Yes | Yes |
//!
//! If the lock-down cannot be set up, nothing is started and the answer is [`Failure::NotConfined`].
//! What it does not stop: a llama-server that was taken over can still find out whether a file with a
//! certain name exists, and on Linux its size and date, but not what is in it. Linux needs a kernel with
//! Landlock (5.13 or later). On Windows, files on drives without access rights, such as many USB sticks,
//! may be readable; this was not tested.
//!
//! Windows keeps two things for the user: a profile of the AppContainer, "Nearfold.ModelRunner", and the
//! right of that container to read the two programs and the model file.
//!
//! Questions, answers and paths are never logged. There is no log, llama-server's own is off, `Debug`
//! output holds only sizes, and errors are fixed words. Crash reports are off, because they can hold
//! parts of a question.

mod message;
#[doc(hidden)]
pub mod platform;
mod runner;
mod trusted;

pub use message::{Answer, Failure, Message, Purpose, Question, Role};
pub use runner::{Limits, MAX_TEXTS, Programs, Runner};
pub use trusted::{TRUSTED, TrustedModel};

/// The oldest llama.cpp build that is accepted. Older ones have known holes in how they open models.
pub const OLDEST_BUILD: u32 = 13368;

#[doc(hidden)]
pub mod wire {
    pub use crate::message::{Reply, Request, Setup, Stamp, read_line, write_line};
}
