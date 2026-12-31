//! Reads duration, format, resolution and basic tags from audio and video files (DOC-10).
//!
//! Only the descriptions that these files carry are read. Sound and pictures are never decoded or
//! played, and cover pictures are skipped. Every number in a file is a claim by whoever made it, so
//! a file that lies about its length gives a wrong duration.
//!
//! Every file is treated as hostile. This crate only reads from the reader it is given: it opens no
//! path, writes nothing, starts nothing and has no network code. [`Limits`] bound the time, the memory
//! and what comes back. The caller decides which files may be read, and must not pass cloud-only files
//! or links.

mod formats;
mod input;
mod text;
mod types;

use input::{Guard, Input};
use std::io::{Read, Seek};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub use types::{Audio, Codec, Format, Limits, MediaInfo, Reason, Tags, Video};

/// Reads one file. The format is recognised by the content, never by a name.
///
/// `cancelled` is asked often, from this thread. A damaged file still gives what was read before the
/// damage, with [`MediaInfo::incomplete`] set. It is an error only if there was nothing.
pub fn read(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<MediaInfo, Reason> {
    // A mistake in a reader must cost one file, not the whole run.
    catch_unwind(AssertUnwindSafe(|| {
        let guard = Guard::new(limits, cancelled);
        let mut input = Input::new(input, &guard)?;
        let format = formats::recognise(&mut input)?;
        let mut info = MediaInfo::new(format);
        match formats::read(&mut input, &mut info) {
            Ok(()) => {}
            Err(Reason::Damaged | Reason::TooManyEntries) if info.says_something() => {
                info.incomplete = true;
            }
            Err(reason) => return Err(reason),
        }
        Ok(info)
    }))
    .unwrap_or(Err(Reason::Internal))
}
