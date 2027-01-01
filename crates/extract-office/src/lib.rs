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
mod legacy;
mod out;
mod package;
mod powerpoint;
mod rar;
mod text;
mod types;
mod word;
mod xml;

use guard::{Guard, Source, Stop};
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
        let result = read(input, kind, limits, &mut out);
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

fn read(
    input: impl Read + Seek,
    kind: Kind,
    limits: &Limits,
    out: &mut Out<'_>,
) -> guard::Result<()> {
    match kind {
        Kind::Text | Kind::Code => return text::lines(input, limits, out),
        Kind::Markdown => return text::markdown(input, limits, out),
        Kind::Csv => return text::csv(input, limits, out),
        Kind::Word | Kind::Excel | Kind::PowerPoint => {}
    }
    // The content says which generation of the format it is; names are often wrong about that.
    let mut source = Source::new(input, out.guard)?;
    let old = legacy::is_ole(&mut source, out.guard)?;
    match (kind, old) {
        (Kind::Excel, true) => legacy::excel(source, limits, out),
        (Kind::Excel, false) => excel::read(source, limits, out),
        (Kind::PowerPoint, true) => legacy::powerpoint(source, limits, out),
        (Kind::PowerPoint, false) => powerpoint::read(source, limits, out),
        (_, true) => legacy::word(source, limits, out),
        (_, false) => word::read(source, limits, out),
    }
}

/// Lists what a ZIP file says it contains. Nothing inside it is unpacked or opened.
pub fn list_zip(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<ZipListing, Reason> {
    listed(limits, cancelled, |guard| {
        archive::list(input, limits, guard)
    })
}

/// The same for a RAR file.
pub fn list_rar(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<ZipListing, Reason> {
    listed(limits, cancelled, |guard| rar::list(input, limits, guard))
}

fn listed(
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    list: impl FnOnce(&Guard<'_>) -> guard::Result<ZipListing>,
) -> Result<ZipListing, Reason> {
    contain(|| {
        list(&Guard::new(limits, cancelled)).map_err(|stop| match stop {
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
