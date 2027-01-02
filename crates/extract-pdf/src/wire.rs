//! Messages between the caller and the worker: one JSON object per line, as outlined in
//! docs/CONTRACTS.md. The request is followed by the bytes of the file, so the worker never learns
//! its path. The caller then keeps the pipe open: when it closes, the worker stops.

use crate::{Failure, Limits, Ocr, Page};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    pub bytes: u64,
    pub picture: bool,
    pub tables: bool,
    #[serde(default)]
    pub small_picture: Option<u32>,
    /// From 1. Later than 1 when a worker takes over from one that stopped.
    pub first_page: u32,
    pub ocr: Option<Ocr>,
    /// The folder for Tesseract's temporary files. Exists when `ocr` is given.
    pub scratch: Option<PathBuf>,
    pub limits: Limits,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    /// The number of pages in the document.
    Opened(u32),
    Part(Page),
    Done,
    Failed(Failure),
}
