//! Finds tables in Word, Excel and CSV files (DOC-08) and writes them as CSV with their source.
//!
//! Every file is treated as hostile, under the same rules and limits as in `nearfold-extract-office`:
//! this crate only reads from the reader it is given, opens no path, writes no file and has no network
//! code. Run it where documents are read, in the separate process.
//!
//! What it does not do: PowerPoint and the Office formats from before 2007 (`.doc`, `.xls`).
//! Tables in the headers, footers and notes of a Word file are left out. It never guesses which row is
//! the heading, and never calculates a formula. Tables of PDFs come from `nearfold-extract-pdf`.

mod csv;
mod excel;
mod export;
mod table;
mod word;

// The container and XML layers of the Office reader, with their protection against hostile files. They
// are compiled from the same files, so that a fix there is a fix here. They cannot be reached through
// that crate's public interface.
#[allow(dead_code)]
#[path = "../../extract-office/src/guard.rs"]
mod guard;
#[allow(dead_code)]
#[path = "../../extract-office/src/out.rs"]
mod out;
#[allow(dead_code)]
#[path = "../../extract-office/src/package.rs"]
mod package;
#[allow(dead_code)]
#[path = "../../extract-office/src/excel.rs"]
mod values;
#[allow(dead_code)]
#[path = "../../extract-office/src/xml.rs"]
mod xml;

/// The names that the shared files above expect.
mod types {
    pub use nearfold_extract_office::{Limits, Part, Place, Reason, Summary};
}

use guard::{Guard, Source, Stop};
use nearfold_extract_office::{Kind, Reason};
use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use table::Out;

pub use export::Export;
pub use table::{Doubt, Limits, Place, Summary, Table};

/// How `.doc`, `.xls` and password-protected Office files start.
const OLD_CONTAINER: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

/// Reads every table of one file and hands it to `sink`, in the order of the file.
///
/// On an error, discard the tables already received. `cancelled` is asked often, from this thread.
pub fn read(
    mut input: impl Read + Seek,
    kind: Kind,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    sink: &mut dyn FnMut(Table),
) -> Result<Summary, Reason> {
    let work = || {
        let mut out = Out::new(limits, sink);
        let result = match kind {
            Kind::Csv => csv::read(input, limits, cancelled, &mut out),
            Kind::Word | Kind::Excel => {
                refuse_old(&mut input, kind, limits, cancelled)?;
                let guard = Guard::new(&limits.file, cancelled);
                Source::new(input, &guard).and_then(|source| match kind {
                    Kind::Word => word::read(source, limits, &guard, &mut out),
                    _ => excel::read(source, limits, &guard, &mut out),
                })
            }
            _ => return Err(Reason::Unsupported),
        };
        match result {
            Ok(()) => Ok(out.summary),
            Err(Stop::Full) => {
                out.summary.truncated = true;
                Ok(out.summary)
            }
            Err(Stop::Because(reason)) => Err(reason),
        }
    };
    // A bug in a parser must cost one file, not the whole run.
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(Reason::Internal))
}

fn refuse_old(
    input: &mut (impl Read + Seek),
    kind: Kind,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Reason> {
    let mut start = Vec::new();
    input
        .seek(SeekFrom::Start(0))
        .and_then(|_| input.by_ref().take(8).read_to_end(&mut start))
        .map_err(|_| Reason::Unreadable)?;
    if start != OLD_CONTAINER {
        return Ok(());
    }
    // The text reader can tell a file with a password from an old one.
    nearfold_extract_office::extract(input, kind, &limits.file, cancelled, &mut |_| {})?;
    Err(Reason::Unsupported)
}
