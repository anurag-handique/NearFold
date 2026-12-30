//! Reads text out of text, code and Office files, and lists ZIP files without unpacking them.
//!
//! Every file is treated as hostile. This crate only reads from the reader it is given: it opens no
//! path, writes nothing, starts nothing and has no network code. Macros, embedded files and links to
//! other places are never read. Limits bound the time, the memory and the amount of text, and one
//! call reads one file, so a file that fails says nothing about the next one.
//!
//! The caller decides which files may be read, and must not pass cloud-only files or links.

mod archive;
mod excel;
mod guard;
mod kind;
mod out;
mod package;
mod powerpoint;
mod text;
mod types;
mod word;
mod xml;

use guard::{Guard, Stop};
use out::Out;
use std::io::{Read, Seek};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub use archive::{Modified, ZipEntry, ZipListing};
pub use kind::Kind;
pub use types::{Limits, NoteKind, Part, Place, Reason, Summary};

/// Reads the text of one file and hands it to `sink` piece by piece, in reading order.
///
/// On an error, discard the pieces already received: they are only part of the file.
/// `cancelled` is asked often, from this thread.
pub fn extract(
    input: impl Read + Seek,
    kind: Kind,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    sink: &mut dyn FnMut(Part<'_>),
) -> Result<Summary, Reason> {
    contain(|| {
        let guard = Guard::new(limits, cancelled);
        let mut out = Out::new(&guard, limits, sink);
        let result = match kind {
            Kind::Text | Kind::Code => text::lines(input, limits, &mut out),
            Kind::Markdown => text::markdown(input, limits, &mut out),
            Kind::Csv => text::csv(input, limits, &mut out),
            Kind::Word => word::read(input, limits, &mut out),
            Kind::Excel => excel::read(input, limits, &mut out),
            Kind::PowerPoint => powerpoint::read(input, limits, &mut out),
        };
        match result {
            Ok(()) => Ok(out.summary),
            Err(Stop::Full) => {
                out.summary.truncated = true;
                Ok(out.summary)
            }
            Err(Stop::Because(reason)) => Err(reason),
        }
    })
}

/// Lists what a ZIP file says it contains. Nothing inside it is unpacked or opened.
pub fn list_zip(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<ZipListing, Reason> {
    contain(|| {
        let guard = Guard::new(limits, cancelled);
        archive::list(input, limits, &guard).map_err(|stop| match stop {
            Stop::Because(reason) => reason,
            Stop::Full => Reason::TooLarge,
        })
    })
}

/// A bug in a parser must cost one file, not the whole run. Running out of memory or stack cannot be
/// caught here; the separate worker process (DOC-01) is for that.
fn contain<T>(work: impl FnOnce() -> Result<T, Reason>) -> Result<T, Reason> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(Reason::Internal))
}
