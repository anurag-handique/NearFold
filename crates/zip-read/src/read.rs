//! ARC-02: the text of the documents inside a ZIP, for the content index.

use crate::guard::Guard;
use crate::item::{Broken, Items, Next, Packed, list};
use crate::types::{Limits, Reason};
use nearfold_extract_office::{Kind, Part, Summary, ZipEntry, extract};
use std::convert::Infallible;
use std::io::{Cursor, Read, Seek};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

/// How much one ZIP may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct ReadLimits {
    /// For listing the ZIP, and for each document inside it.
    pub document: Limits,
    /// Each document is held in memory while it is read. Larger ones are refused.
    pub item_bytes: u64,
    /// Unpacked from the ZIP, all documents together.
    pub unpacked_bytes: u64,
    /// Text handed over, all documents together.
    pub output_bytes: usize,
    /// All documents together.
    pub time: Duration,
}

impl Default for ReadLimits {
    fn default() -> Self {
        Self {
            document: Limits {
                // A document inside is itself packed, so this counts for each of them again.
                unpacked_bytes: 256 << 20,
                ..Limits::default()
            },
            item_bytes: 64 << 20,
            unpacked_bytes: 1 << 30,
            output_bytes: 64 << 20,
            time: Duration::from_secs(300),
        }
    }
}

/// What to do with one item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Leave,
    Read(Kind),
    /// Unpack it and hand over the bytes, for a kind that this crate cannot read, such as PDF.
    Bytes,
}

/// What [`read_documents`] hands over. `Start` comes first for each item and `End` last.
#[derive(Debug)]
pub enum Event<'a> {
    /// `number` is the position in the list of [`list_zip`](nearfold_extract_office::list_zip), from 0.
    /// It stays clear when two items share a name.
    Start {
        number: usize,
        entry: &'a ZipEntry,
    },
    Text(Part<'a>),
    /// The whole item, once, for [`Pick::Bytes`].
    Bytes(&'a [u8]),
    /// After an error, discard what came since `Start`. A summary comes for [`Pick::Read`] only.
    End(Result<Option<Summary>, Reason>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadReport {
    pub read: u64,
    /// Items that were picked but could not be read. Each had its own `End`.
    pub failed: u64,
    /// Archives inside this one. They are never opened.
    pub nested: u64,
    /// A limit for the whole ZIP was reached, so items after this point are missing. Those before it are
    /// complete.
    pub stopped: Option<Reason>,
}

/// Picks by name, as for files on disk. It leaves out PDFs, and files that usually hold passwords.
/// Rules of the person, such as excluded folders, are for the caller to add.
pub fn by_name(entry: &ZipEntry) -> Pick {
    let name = entry.name.rsplit('/').next().unwrap_or_default();
    Kind::from_name(name).map_or(Pick::Leave, Pick::Read)
}

/// Reads every item that `pick` chooses, straight from the ZIP. Nothing is written to disk.
///
/// Folders, links and archives are never picked, whatever `pick` says. One bad item never stops the
/// others. On an error, discard everything.
pub fn read_documents(
    mut input: impl Read + Seek,
    limits: &ReadLimits,
    cancelled: &dyn Fn() -> bool,
    pick: &dyn Fn(&ZipEntry) -> Pick,
    sink: &mut dyn FnMut(Event<'_>),
) -> Result<ReadReport, Reason> {
    let work = || {
        let started = Instant::now();
        let entries = list(&mut input, &limits.document, cancelled)?;
        let whole = Limits {
            time: limits.time,
            ..limits.document.clone()
        };
        let guard = Guard::new(&whole, cancelled);
        let mut report = ReadReport::default();
        let mut unpacked = limits.unpacked_bytes;
        let mut output = limits.output_bytes;
        let mut each = |number: usize, entry: &ZipEntry, packed: Packed<'_, '_, _>| {
            if entry.nested {
                report.nested += 1;
            }
            if entry.folder || entry.link || entry.nested {
                return Ok(Next::Go);
            }
            let pick = pick(entry);
            if pick == Pick::Leave {
                return Ok(Next::Go);
            }
            // The size can be trusted as an upper bound: an item that holds more is refused.
            let fits = entry.size <= limits.item_bytes;
            if fits && entry.size > unpacked || output == 0 {
                report.stopped = Some(Reason::TooLarge);
                return Ok(Next::Stop);
            }
            sink(Event::Start { number, entry });
            let read = || {
                if !fits {
                    return Err(Broken::Item(Reason::TooLarge));
                }
                let mut bytes = Vec::new();
                let result = packed.unpack::<Infallible>(&mut |piece| {
                    bytes.extend_from_slice(piece);
                    Ok(())
                });
                // Also when it failed, so that broken items cost something too.
                unpacked = unpacked.saturating_sub(bytes.len() as u64);
                result?;
                let Pick::Read(kind) = pick else {
                    sink(Event::Bytes(&bytes));
                    return Ok(None);
                };
                let left = limits.time.saturating_sub(started.elapsed());
                let own = Limits {
                    time: limits.document.time.min(left),
                    output_bytes: limits.document.output_bytes.min(output),
                    ..limits.document.clone()
                };
                let mut text = |part: Part<'_>| {
                    output = output.saturating_sub(part.text.len());
                    sink(Event::Text(part));
                };
                extract(Cursor::new(&bytes), kind, &own, cancelled, &mut text)
                    .map(Some)
                    .map_err(|reason| match reason {
                        Reason::Cancelled => Broken::File(reason),
                        _ => Broken::Item(reason),
                    })
            };
            let result = match read() {
                Ok(summary) => Ok(summary),
                Err(Broken::Item(reason)) => Err(reason),
                Err(Broken::File(reason)) => {
                    sink(Event::End(Err(reason)));
                    return Err(reason);
                }
                Err(Broken::Write(never)) => match never {},
            };
            if result.is_ok() {
                report.read += 1;
            } else {
                report.failed += 1;
            }
            sink(Event::End(result));
            Ok(Next::Go)
        };
        let result =
            Items::open(input, &guard).and_then(|mut items| items.walk(&entries, &mut each));
        match result {
            Ok(()) => {}
            // What came before is complete and worth keeping.
            Err(Reason::TimedOut) => report.stopped = Some(Reason::TimedOut),
            Err(reason) => return Err(reason),
        }
        Ok(report)
    };
    // A bug in a parser must cost one file, not the whole run.
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(Reason::Internal))
}
