//! Reads the text of a PDF page by page, with OCR for pages that are only pictures. Photos and other
//! pictures are read the same way, as a document with one page.
//!
//! Every file is untrusted, so nothing is parsed in the calling process. [`extract`] starts a small
//! worker program (`neofile-extract-pdf`, built by this crate), sends it the file and receives pages
//! back. If the worker crashes, stalls or uses too much memory on a page, that page is reported and
//! reading goes on with the next one.
//!
//! The crate opens no network connection and logs nothing, and its errors are fixed words that never
//! quote a document. Crash reports by the operating system are turned off for the worker and for
//! Tesseract, because they can hold parts of a document. The only place it writes to is a temporary
//! folder for Tesseract, which is deleted afterwards. The file's path is never passed on; the caller opens the file after its own checks (approved folder, no links, not
//! cloud-only).

mod extract;
mod image;
mod photo;
mod platform;
mod scratch;
mod small;
mod tables;
mod tesseract;
mod wire;
mod worker;

pub use extract::{extract, extract_bytes};
pub use scratch::{clear_leftovers, wait_until_deleted};
#[doc(hidden)]
pub use worker::run as run_worker;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// One page, in document order. Every page of the document is delivered once unless [`extract`]
/// returns an error, and pages delivered before an error are still good.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Position in the document, from 1. A number printed on the page can differ.
    pub number: u32,
    /// May be empty: a blank page is not a problem.
    pub text: String,
    pub source: Source,
    /// Set when the text may be missing or incomplete.
    pub problem: Option<Problem>,
    /// Only with [`Options::tables`], and then `text` is empty.
    #[serde(default)]
    pub tables: Vec<FoundTable>,
    /// Only with [`Options::small_picture`], and then `text` is empty: a JPEG picture, made by the worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small: Option<Vec<u8>>,
}

/// A table as it looks on the page. Its cells are text from an untrusted file.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundTable {
    pub rows: Vec<Vec<String>>,
    /// Some cells are merged. Each gives its text once, in its first place.
    pub merged: bool,
    pub doubt: Option<Doubt>,
}

/// Why a table may be wrong. A PDF holds letters and lines at places on a page, not tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    /// Nothing is drawn between the columns, so they were worked out from the gaps in the text.
    Gaps,
    /// The rows do not have the same columns, or not all of the text there found a cell.
    Uneven,
    /// The file does not say what some of the letters are.
    Letters,
}

/// Leaves the text out, so that it cannot reach a log or an error message by accident.
impl fmt::Debug for Page {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Page")
            .field("number", &self.number)
            .field("text_bytes", &self.text.len())
            .field("source", &self.source)
            .field("problem", &self.problem)
            .field("tables", &self.tables.len())
            .field("small", &self.small.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Text stored in the PDF.
    Text,
    /// Text recognised from a picture of the page. `confidence` is Tesseract's own estimate, from 0
    /// to 100: a hint for the reader, not a measured accuracy.
    Ocr { confidence: f32 },
}

/// Why a page may lack text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The page is damaged or uses something the engine cannot read.
    Unreadable,
    /// The page needs OCR and [`Options::ocr`] was not given.
    NeedsOcr,
    /// Tesseract could not be started or reported a failure.
    OcrFailed,
    /// The page took too long.
    TimeLimit,
    /// The worker stopped on this page: a crash, or more memory than allowed.
    Crashed,
    /// The page has more text than [`Limits::page_text_bytes`]; the rest was cut.
    TextLimit,
}

/// Why reading the file ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// The file could not be read, or is not an ordinary file.
    Unreadable,
    /// Not a PDF, or not a picture when one was announced, or too damaged to open.
    NotAPdf,
    /// The PDF asks for a password.
    PasswordNeeded,
    /// Larger than [`Limits::file_bytes`].
    TooLarge,
    /// More pages than [`Limits::pages`]; the first ones were delivered.
    TooManyPages,
    /// Opening the file, or the whole file, took too long.
    TimeLimit,
    /// The worker stopped while opening the file, or on too many pages.
    Crashed,
    /// The caller asked to stop.
    Cancelled,
    /// The worker program could not be started, or [`Options`] are not valid.
    NotAvailable,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Without this, pages that need OCR are reported as [`Problem::NeedsOcr`].
    pub ocr: Option<Ocr>,
    /// The file is a JPEG or PNG picture instead of a PDF.
    pub picture: bool,
    /// Hand over the tables of each page instead of its text. Pages that are pictures have none.
    pub tables: bool,
    /// Hand over a small picture of the first page, or of the picture, and nothing else. The number is its
    /// longest side in pixels.
    pub small_picture: Option<u32>,
    pub limits: Limits,
}

/// Where Tesseract is. Every path must be absolute: nothing is ever searched for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ocr {
    /// The `tesseract` program, version 5. It must be in the folder of the worker program or below
    /// it, after following links; any other is refused.
    pub program: PathBuf,
    /// The folder with the `.traineddata` files. When it holds `osd.traineddata`, pages scanned
    /// sideways or upside down are turned first.
    pub data: PathBuf,
    /// A private folder of the app for temporary files. Each document gets its own folder inside it,
    /// which is deleted when the document is done, also after a crash.
    pub temporary: PathBuf,
    /// Language codes such as `eng` and `hin`, most likely first. Each one makes OCR slower.
    pub languages: Vec<String>,
}

/// Limits for one file. The defaults are starting points, not measured on a person's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub file_bytes: u64,
    pub pages: u32,
    pub page_text_bytes: usize,
    /// For the worker.
    pub memory_bytes: usize,
    /// For Tesseract, which is a separate program.
    pub ocr_memory_bytes: u64,
    /// For opening the file, and again for each page, OCR included.
    pub page_time: Duration,
    /// For Tesseract on one page. Must be shorter than `page_time`.
    pub ocr_time: Duration,
    pub total_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 512 * 1024 * 1024,
            pages: 20_000,
            page_text_bytes: 4 * 1024 * 1024,
            memory_bytes: 1536 * 1024 * 1024,
            ocr_memory_bytes: 1024 * 1024 * 1024,
            page_time: Duration::from_secs(60),
            ocr_time: Duration::from_secs(40),
            total_time: Duration::from_secs(60 * 60),
        }
    }
}
