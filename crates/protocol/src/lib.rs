//! Messages between Nearfold and the document worker: one JSON object per line, over the worker's
//! standard input and output, as outlined in docs/CONTRACTS.md.
//!
//! ```text
//! app                              worker
//! Setup                     ->
//!                           <-     Ready, or Failed when it cannot work safely
//! Extract, with the file    ->
//!                           <-     Started, Items (any number), then Done or Failed
//! Cancel, at any time       ->     Failed soon after, unless the document was just finished
//! ```
//!
//! Then the next `Extract`. The worker ends when its input closes. It is given open files, never
//! paths, so it can only read what the app has already checked and opened.
//!
//! Text, headings and names from documents are left out of every `Debug` output here, and errors are
//! fixed words, so that neither can carry a document into a log.

mod document;
mod wire;

pub use document::*;
pub use wire::{read_line, write_line};

use serde::{Deserialize, Serialize};

/// Raised when a message changes its meaning. The app and its worker ship together, so a difference
/// means a broken installation.
pub const VERSION: u32 = 1;

/// From the app to the worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Once, before anything else.
    Setup(Box<Setup>),
    Extract {
        /// Repeated in every reply about this document.
        id: u64,
        kind: Kind,
        /// Windows: the file's handle, already opened inside the worker. Elsewhere the open file
        /// travels beside this message and the number means nothing.
        file: u64,
    },
    Cancel {
        id: u64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setup {
    pub version: u32,
    pub limits: Limits,
    pub ocr: Option<Ocr>,
}

/// From the worker to the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ready,
    /// The worker cannot be used at all.
    Refused,
    Started {
        id: u64,
    },
    Items {
        id: u64,
        items: Vec<Item>,
    },
    Done {
        id: u64,
        summary: Summary,
    },
    Failed {
        id: u64,
        failure: Failure,
    },
}
