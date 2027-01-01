//! Lists RAR files from the headers between their packed files. Nothing is unpacked, and this crate cannot: the format
//! of the headers is published (<https://www.rarlab.com/technote.htm>), the licence of UnRAR covers the unpacking.

use crate::archive::{
    DIRECTORY_BYTES, Modified, ZipEntry, ZipListing, is_archive, is_bomb, is_unsafe,
};
use crate::guard::{Guard, Result, Source, Stop};
use crate::types::{Limits, Reason};
use std::io::{Read, Seek, SeekFrom};

const START: &[u8] = b"Rar!\x1a\x07";
/// The format's own limit for RAR 5. The older one cannot say more than 64 KiB.
const HEADER_BYTES: u64 = 2 << 20;
/// Headers are small and lie far apart, so little is read around each.
const STEP: usize = 512;
/// Longer names than any system allows are shown cut anyway.
const NAME: usize = 4096;

pub fn list(input: impl Read + Seek, limits: &Limits, guard: &Guard<'_>) -> Result<ZipListing> {
    let mut rar = Rar {
        source: Source::new(input, guard)?.with_step(STEP),
        guard,
        most: limits.zip_entries,
        listing: ZipListing::default(),
    };
    let mut start = [0; 7];
    let read = rar.source.read_exact(&mut start);
    if guard.must_stop() {
        return Err(guard.explain(Reason::Unreadable));
    }
    if read.is_err() || &start[..6] != START {
        // The format before 1996.
        let old = start.starts_with(b"RE~^");
        return Err(if old {
            Reason::Unsupported
        } else {
            Reason::WrongType
        }
        .into());
    }
    guard.directory_left.set(Some(DIRECTORY_BYTES));
    match start[6] {
        0 => rar.old()?,
        1 if rar.bytes(1)? == [0] => rar.five()?,
        _ => return Err(Reason::Unsupported.into()),
    }
    if is_bomb(&rar.listing) {
        return Err(Reason::SuspiciousCompression.into());
    }
    Ok(rar.listing)
}

struct Rar<'a, R> {
    source: Source<'a, R>,
    guard: &'a Guard<'a>,
    most: usize,
    listing: ZipListing,
}

impl<R: Read + Seek> Rar<'_, R> {
    fn bytes(&mut self, count: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        (&mut self.source)
            .take(count)
            .read_to_end(&mut bytes)
            .map_err(|_| self.guard.explain(Reason::Damaged))?;
        if bytes.len() as u64 == count {
            Ok(bytes)
        } else {
            Err(Reason::Damaged.into())
        }
    }

    /// Goes past packed bytes, which have to be there.
    fn skip(&mut self, count: u64) -> Result<()> {
        let here = self.here()?;
        let to = here
            .checked_add(count)
            .filter(|&to| to <= self.source.size())
            .ok_or(Reason::Damaged)?;
        self.source
            .seek(SeekFrom::Start(to))
            .map_err(|_| Reason::Damaged)?;
        Ok(())
    }

    fn here(&mut self) -> Result<u64> {
        Ok(self.source.stream_position().map_err(|_| Reason::Damaged)?)
    }

    fn push(&mut self, entry: ZipEntry) -> Result<()> {
        if self.listing.entries.len() >= self.most {
            return Err(Reason::TooManyEntries.into());
        }
        self.listing.size = self.listing.size.saturating_add(entry.size);
        self.listing.packed = self.listing.packed.saturating_add(entry.packed);
        self.listing.entries.push(entry);
        Ok(())
    }

    /// RAR 1.5 to 4.
    fn old(&mut self) -> Result<()> {
        // Many of these have no mark at the end.
        while self.here()? < self.source.size() {
            self.guard.check()?;
            let start = self.bytes(7)?;
            let size = u64::from(u16::from_le_bytes([start[5], start[6]]));
            let mut whole = start.clone();
            whole.extend(self.bytes(size.checked_sub(7).ok_or(Reason::Damaged)?)?);
            let (kind, flags) = (start[2], u16::from_le_bytes([start[3], start[4]]));
            let mut fields = Fields(&whole[7..]);
            let is_file = kind == 0x74;
            let mut packed = 0;
            if is_file || kind == 0x7a || flags & 0x8000 != 0 {
                packed = u64::from(fields.u32()?);
            }
            // Comments of very old archives count only a part of the header.
            if matches!(kind, 0x73 | 0x74 | 0x7a) {
                let sum = crc32fast::hash(&whole[2..old_summed(kind, flags, &whole)?]);
                if sum.to_le_bytes()[..2] != start[..2] {
                    return Err(Reason::Damaged.into());
                }
            }
            match kind {
                0x73 => {
                    if flags & 0x80 != 0 {
                        return Err(Reason::PasswordProtected.into());
                    }
                    self.listing.partial |= flags & 1 != 0;
                }
                0x74 | 0x7a => {
                    let entry = old_file(&mut fields, flags, &mut packed)?;
                    if is_file {
                        self.push(entry)?;
                    }
                }
                0x7b => return Ok(()),
                0x72..=0x79 => {}
                _ => return Err(Reason::Damaged.into()),
            }
            self.skip(packed)?;
        }
        Ok(())
    }

    fn five(&mut self) -> Result<()> {
        loop {
            self.guard.check()?;
            let sum = self.bytes(4)?;
            let mut counted = Vec::new();
            let size = loop {
                counted.extend(self.bytes(1)?);
                if counted.last().is_some_and(|byte| byte & 0x80 == 0) {
                    break Fields(&counted).number()?;
                }
                if counted.len() == 3 {
                    return Err(Reason::Damaged.into());
                }
            };
            if size > HEADER_BYTES {
                return Err(Reason::Damaged.into());
            }
            let header = self.bytes(size)?;
            counted.extend(&header);
            if crc32fast::hash(&counted).to_le_bytes() != sum[..] {
                return Err(Reason::Damaged.into());
            }
            let mut fields = Fields(&header);
            let (kind, flags) = (fields.number()?, fields.number()?);
            let extra = if flags & 1 != 0 { fields.number()? } else { 0 };
            let packed = if flags & 2 != 0 { fields.number()? } else { 0 };
            let extra = fields.split_end(extra)?;
            match kind {
                1 => self.listing.partial |= fields.number()? & 1 != 0,
                2 => {
                    let entry = file(&mut fields, extra, packed)?;
                    self.push(entry)?;
                }
                4 => return Err(Reason::PasswordProtected.into()),
                5 => return Ok(()),
                // 3 holds what programs keep for themselves. Others are to be skipped, the format says.
                _ => {}
            }
            self.skip(packed)?;
        }
    }
}

/// How much of an old header its checksum covers.
fn old_summed(kind: u8, flags: u16, whole: &[u8]) -> Result<usize> {
    let end = match kind {
        // A comment inside the header has a checksum of its own.
        0x73 if flags & 2 != 0 => 13,
        0x74 if flags & 8 != 0 => {
            let name = whole.get(26..28).ok_or(Reason::Damaged)?;
            32 + usize::from(u16::from_le_bytes([name[0], name[1]]))
        }
        _ => whole.len(),
    };
    if end > whole.len() {
        return Err(Reason::Damaged.into());
    }
    Ok(end)
}

fn old_file(fields: &mut Fields<'_>, flags: u16, packed: &mut u64) -> Result<ZipEntry> {
    let mut size = u64::from(fields.u32()?);
    let system = fields.take(1)?[0];
    fields.take(4)?;
    let time = fields.u32()?;
    fields.take(2)?;
    let name = usize::from(fields.u16()?);
    let attributes = fields.u32()?;
    if flags & 0x100 != 0 {
        *packed |= u64::from(fields.u32()?) << 32;
        size |= u64::from(fields.u32()?) << 32;
    }
    let name = fields.take(name)?;
    let name = if flags & 0x200 != 0 {
        old_name(name)?
    } else {
        String::from_utf8_lossy(name).into_owned()
    };
    let folder = flags & 0xe0 == 0xe0;
    Ok(entry(
        name,
        ZipEntry {
            size,
            packed: *packed,
            modified: Some(Modified {
                year: 1980 + (time >> 25) as u16,
                month: (time >> 21 & 15) as u8,
                day: (time >> 16 & 31) as u8,
                hour: (time >> 11 & 31) as u8,
                minute: (time >> 5 & 63) as u8,
                second: (time & 31) as u8 * 2,
            }),
            folder,
            encrypted: flags & 4 != 0,
            link: system == 3 && attributes & 0xf000 == 0xa000,
            ..ZipEntry::default()
        },
    ))
}

/// A name in an old code page, and after a zero how to make UTF-16 of it.
fn old_name(bytes: &[u8]) -> Result<String> {
    let Some(zero) = bytes.iter().position(|&byte| byte == 0) else {
        return Ok(String::from_utf8_lossy(bytes).into_owned());
    };
    let (plain, mut code) = (&bytes[..zero], Fields(&bytes[zero + 1..]));
    let mut name: Vec<u16> = Vec::new();
    if code.0.is_empty() {
        return Ok(String::from_utf8_lossy(plain).into_owned());
    }
    let high = u16::from(code.byte()?) << 8;
    'all: while let Ok(kinds) = code.byte() {
        for shift in [6, 4, 2, 0] {
            if code.0.is_empty() {
                break 'all;
            }
            let first = code.byte()?;
            match kinds >> shift & 3 {
                0 => name.push(u16::from(first)),
                1 => name.push(high | u16::from(first)),
                2 => name.push(u16::from(first) | u16::from(code.byte()?) << 8),
                _ => {
                    let (add, high) = if first & 0x80 != 0 {
                        (code.byte()?, high)
                    } else {
                        (0, 0)
                    };
                    let from = name.len();
                    let copied = plain
                        .get(from..from + usize::from(first & 0x7f) + 2)
                        .ok_or(Reason::Damaged)?;
                    name.extend(
                        copied
                            .iter()
                            .map(|&byte| high | u16::from(byte.wrapping_add(add))),
                    );
                }
            }
            if name.len() > NAME {
                return Err(Reason::Damaged.into());
            }
        }
    }
    Ok(String::from_utf16_lossy(&name))
}

fn file(fields: &mut Fields<'_>, mut extra: Fields<'_>, packed: u64) -> Result<ZipEntry> {
    let flags = fields.number()?;
    let size = fields.number()?;
    fields.number()?;
    let mut modified = None;
    if flags & 2 != 0 {
        modified = utc(i64::from(fields.u32()?));
    }
    if flags & 4 != 0 {
        fields.take(4)?;
    }
    fields.number()?;
    fields.number()?;
    let name = fields.number()?;
    let name = fields.take(usize::try_from(name).map_err(|_| Reason::Damaged)?)?;
    let (mut encrypted, mut link) = (false, false);
    while !extra.0.is_empty() {
        let size = extra.number()?;
        let size = usize::try_from(size).map_err(|_| Reason::Damaged)?;
        let mut record = Fields(extra.take(size)?);
        match record.number()? {
            1 => encrypted = true,
            3 => {
                let flags = record.number()?;
                if flags & 2 != 0 {
                    modified = if flags & 1 != 0 {
                        utc(i64::from(record.u32()?))
                    } else {
                        let low = u64::from(record.u32()?);
                        let ticks = u64::from(record.u32()?) << 32 | low;
                        // From 1601 to 1970.
                        utc((ticks / 10_000_000) as i64 - 11_644_473_600)
                    };
                }
            }
            // The others are a second name of a file in the archive, which is no way out of it.
            5 => link = matches!(record.number()?, 1..=3),
            _ => {}
        }
    }
    Ok(entry(
        String::from_utf8_lossy(name).into_owned(),
        ZipEntry {
            // The packing program did not know the size.
            size: if flags & 8 != 0 { 0 } else { size },
            packed,
            modified,
            utc: true,
            folder: flags & 1 != 0,
            encrypted,
            link,
            ..ZipEntry::default()
        },
    ))
}

fn entry(name: String, about: ZipEntry) -> ZipEntry {
    ZipEntry {
        nested: !about.folder && is_archive(&name),
        unsafe_name: is_unsafe(&name),
        name: name.replace('\\', "/"),
        ..about
    }
}

/// A date from seconds since 1970, after Howard Hinnant's `civil_from_days`.
fn utc(seconds: i64) -> Option<Modified> {
    let days = seconds.div_euclid(86_400) + 719_468;
    let rest = seconds.rem_euclid(86_400);
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let left = day - (365 * year + year / 4 - year / 100);
    let month = (5 * left + 2) / 153;
    let (day, month) = (left - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    let year = year + era * 400 + i64::from(month <= 2);
    Some(Modified {
        year: year.try_into().ok()?,
        month: month as u8,
        day: day as u8,
        hour: (rest / 3600) as u8,
        minute: (rest / 60 % 60) as u8,
        second: (rest % 60) as u8,
    })
}

/// The rest of a header.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or(Stop::from(Reason::Damaged))?;
        self.0 = rest;
        Ok(taken)
    }

    fn split_end(&mut self, count: u64) -> Result<Self> {
        let at = usize::try_from(count)
            .ok()
            .and_then(|count| self.0.len().checked_sub(count))
            .ok_or(Reason::Damaged)?;
        let (rest, end) = self.0.split_at(at);
        self.0 = rest;
        Ok(Self(end))
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from(self.u16()?) | u32::from(self.u16()?) << 16)
    }

    /// Seven bits in each byte, the lowest first.
    fn number(&mut self) -> Result<u64> {
        let mut number = 0;
        for shift in (0..70).step_by(7) {
            let byte = self.byte()?;
            let part = u64::from(byte & 0x7f);
            // The tenth byte has room for one bit.
            if shift == 63 && part > 1 {
                break;
            }
            number |= part << shift;
            if byte & 0x80 == 0 {
                return Ok(number);
            }
        }
        Err(Reason::Damaged.into())
    }
}
