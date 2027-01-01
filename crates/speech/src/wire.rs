//! What the app and the host say to each other: a line of JSON, after some of them raw sound.

use crate::models::Kind;
use nearfold_model_runner::Failure;
use serde::{Deserialize, Serialize};

pub use nearfold_model_runner::wire::{read_line, write_line};

/// For one answer with bytes.
pub const MOST_BYTES: usize = 256 << 10;

#[derive(Serialize, Deserialize)]
pub struct Setup {
    /// The folder with sherpa-onnx and the model that finds speech.
    pub libraries: String,
    /// The folder with the files of one model, and nothing else.
    pub model: String,
    pub kind: Kind,
    pub files: Vec<String>,
    pub threads: u32,
    pub memory_bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub enum Request {
    Setup(Setup),
    /// `count` samples follow, each two bytes, the low one first. One channel.
    Hear {
        id: u64,
        rate: u32,
        count: usize,
    },
    /// A recording or video of `size` bytes. The host asks for them with [`Reply::Want`].
    Transcribe {
        id: u64,
        size: u64,
    },
    /// The answer to [`Reply::Want`]: `count` bytes follow. Fewer than asked for when the file ends or
    /// cannot be read.
    Bytes {
        count: usize,
    },
    Cancel {
        id: u64,
    },
    /// Only for a voice. `rate` is that of the speaker.
    Speak {
        id: u64,
        rate: u32,
        text: String,
    },
}

#[derive(Serialize, Deserialize)]
pub enum Reply {
    Ready,
    NotReady(Failure),
    /// One stretch of speech.
    Heard {
        id: u64,
        start_ms: u64,
        end_ms: u64,
        text: String,
    },
    Done {
        id: u64,
    },
    /// The next part of what is read aloud. One channel.
    Sound {
        id: u64,
        samples: Vec<i16>,
    },
    /// Bytes of the recording that is being read, at most [`MOST_BYTES`].
    Want {
        id: u64,
        at: u64,
        count: usize,
    },
    /// So much of the recording was heard. `total_ms` is what the file claims.
    Progress {
        id: u64,
        done_ms: u64,
        total_ms: Option<u64>,
    },
    /// The end of a recording. `complete` is false when the rest could not be read or was too long.
    Transcribed {
        id: u64,
        complete: bool,
    },
    /// There is no sound in the file, or none that can be read.
    NoSound {
        id: u64,
    },
    Failed {
        id: u64,
        failure: Failure,
    },
}
