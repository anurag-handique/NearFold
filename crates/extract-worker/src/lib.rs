//! Reads documents in a separate process (DOC-01).
//!
//! Every document is untrusted, so none is ever parsed in the app. An [`Extractor`] starts the worker
//! program (`nearfold-extract-worker`, built by this crate), hands it one open file at a time and
//! passes on what comes back. A document that crashes the worker, hangs it or needs too much memory
//! costs only itself: the next one gets a new worker.
//!
//! ```text
//! app: Extractor -> nearfold-extract-worker      text, code, Office, ZIP lists
//!                     -> nearfold-extract-pdf    PDFs, one process for each
//!                          -> tesseract          OCR, one process for each page
//! ```
//!
//! The worker gets the open file, for reading only, and what kind it is. It is not told the name or the
//! path, and it inherits no other open file. It does run with the person's own rights: keeping it from
//! opening files by itself needs a sandbox, which does not exist yet.
//!
//! Each program ends when the one above it does, however that happens. Crash reports by the operating
//! system are off for all of them, because they can hold parts of a document. Nothing here opens a
//! network connection or writes a log, and errors are fixed words.

mod extractor;
#[doc(hidden)]
pub mod platform;

pub use extractor::{Extractor, archive_kind, kind_of};
pub use nearfold_protocol as protocol;
