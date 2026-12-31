//! Lists ZIP files from their directory alone. Nothing is unpacked, so sizes are what the file claims.

use crate::guard::{Guard, Result, Source};
use crate::types::{Limits, Reason};
use std::io::{Read, Seek};
// Marked unstable by the crate, so an update may need a change here. The stable reader keeps every entry
// in memory at several times its size, and hides entries that share a name.
use zip::unstable::read::ZipIterable;

/// The directory is read once and its names are kept.
pub const DIRECTORY_BYTES: u64 = 64 << 20;
/// Below this size a high ratio is harmless.
const BOMB_FROM: u64 = 1 << 30;
const BOMB_RATIO: u64 = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZipListing {
    pub entries: Vec<ZipEntry>,
    /// Totals as the file claims them.
    pub size: u64,
    pub packed: u64,
    /// One part of a larger archive, so the other files are not here.
    pub partial: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZipEntry {
    /// The full name with `/` between folders. Show it as plain text; never use it as a path.
    pub name: String,
    pub size: u64,
    pub packed: u64,
    pub modified: Option<Modified>,
    /// `modified` is in UTC. Otherwise it is the local time of whoever packed the file.
    pub utc: bool,
    pub folder: bool,
    pub encrypted: bool,
    /// Another archive. It is never opened.
    pub nested: bool,
    /// A link rather than a file.
    pub link: bool,
    /// The name tries to leave the folder it would be extracted to, or is not a plain file name
    /// on Windows: a hidden stream, a device such as `CON.txt`, or a character that is not allowed.
    pub unsafe_name: bool,
}

/// Local time where the file was packed. ZIP does not say which time zone that was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modified {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

pub fn list(input: impl Read + Seek, limits: &Limits, guard: &Guard<'_>) -> Result<ZipListing> {
    let mut source = Source::new(input, guard)?;
    let mut start = [0; 2];
    let is_zip = source.read_exact(&mut start).is_ok() && &start == b"PK";
    if guard.must_stop() {
        return Err(guard.explain(Reason::Unreadable));
    }
    if !is_zip {
        return Err(Reason::WrongType.into());
    }
    let end = source.size();
    guard.directory_left.set(Some(DIRECTORY_BYTES));
    let damaged = |_| guard.explain(Reason::Damaged);
    let mut zip = ZipIterable::try_new(source, Default::default()).map_err(damaged)?;
    if zip.len() > limits.zip_entries {
        return Err(Reason::TooManyEntries.into());
    }
    let mut listing = ZipListing::default();
    let mut places = Vec::with_capacity(zip.len());
    for entry in zip.files().map_err(damaged)? {
        let entry = entry.map_err(damaged)?;
        let raw = entry.name_raw();
        // Many programs write UTF-8 without saying so.
        let name = match std::str::from_utf8(raw) {
            Ok(name) => name.to_owned(),
            Err(_) => entry.name().map_err(damaged)?.into_owned(),
        };
        // A file header has at least 30 bytes before the name.
        let from = entry.header_start();
        let to = from
            .checked_add(30 + raw.len() as u64)
            .and_then(|to| to.checked_add(entry.compressed_size()))
            .filter(|&to| to <= end)
            .ok_or(Reason::Damaged)?;
        places.push((from, to));
        listing.size = listing.size.saturating_add(entry.size());
        listing.packed = listing.packed.saturating_add(entry.compressed_size());
        listing.entries.push(ZipEntry {
            size: entry.size(),
            packed: entry.compressed_size(),
            modified: entry.last_modified().map(|time| Modified {
                year: time.year(),
                month: time.month(),
                day: time.day(),
                hour: time.hour(),
                minute: time.minute(),
                second: time.second(),
            }),
            utc: false,
            folder: entry.is_dir(),
            encrypted: entry.encrypted(),
            nested: !entry.is_dir() && is_archive(&name),
            link: entry.is_symlink(),
            unsafe_name: is_unsafe(&name),
            name: name.replace('\\', "/"),
        });
    }
    // The densest bombs let many items share the same packed bytes.
    places.sort_unstable();
    if places.windows(2).any(|pair| pair[1].0 < pair[0].1) {
        return Err(Reason::Hostile.into());
    }
    if is_bomb(&listing) {
        return Err(Reason::SuspiciousCompression.into());
    }
    Ok(listing)
}

pub fn is_bomb(listing: &ZipListing) -> bool {
    listing.size > BOMB_FROM && listing.size / BOMB_RATIO > listing.packed
}

pub fn is_archive(name: &str) -> bool {
    const EXTENSIONS: &[&str] = &[
        "7z", "ace", "arj", "br", "bz2", "cab", "ear", "gz", "iso", "jar", "lz", "lz4", "lzh",
        "lzma", "rar", "tar", "tbz2", "tgz", "txz", "war", "xz", "z", "zip", "zipx", "zst",
    ];
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| EXTENSIONS.contains(&extension.to_lowercase().as_str()))
}

/// Judged by the rules of Windows on every system, because a ZIP can be moved from one to the other.
pub fn is_unsafe(name: &str) -> bool {
    // A folder's name ends with a slash.
    let path = name.strip_suffix(['/', '\\']).unwrap_or(name);
    path.is_empty() || name.starts_with(['/', '\\']) || path.split(['/', '\\']).any(is_unsafe_part)
}

fn is_unsafe_part(part: &str) -> bool {
    // `./a.txt` is common and harmless. Windows drops other dots and spaces at the end, so that two
    // names become one; that covers `..` too.
    (part != "." && part.ends_with(['.', ' ']))
        // A colon starts a drive or a hidden stream.
        || part.contains([':', '<', '>', '"', '|', '?', '*'])
        || part.chars().any(char::is_control)
        || is_device(part)
}

/// Windows opens a device instead of a file for these names, whatever the extension.
fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    if let Some(port) = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
    {
        let mut port = port.chars();
        // Windows counts the raised digits as well.
        return matches!(port.next(), Some('0'..='9' | '¹' | '²' | '³')) && port.next().is_none();
    }
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    )
}
