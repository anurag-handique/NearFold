//! The container of the old formats: a small file system inside one file.

use super::{Bytes, utf16};
use crate::guard::{Guard, Result, Source};
use crate::types::{Limits, Reason};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};

const SIGNATURE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
/// Text streams are held in memory. Pictures lie in other streams, which are not read.
const MAX_STREAM: u64 = 256 << 20;
const MAX_DIRECTORY: u64 = 16 << 20;
/// Sector numbers from here on have special meanings, such as "end" and "free".
const LAST_SECTOR: u32 = 0xffff_fffa;

/// True for an old Office file, or a new one with a password. Leaves the position at the start.
pub fn is_ole<R: Read + Seek>(source: &mut Source<'_, R>, guard: &Guard<'_>) -> Result<bool> {
    let mut start = Vec::new();
    let read = source.by_ref().take(8).read_to_end(&mut start);
    read.and_then(|_| source.seek(SeekFrom::Start(0)))
        .map_err(|_| guard.explain(Reason::Unreadable))?;
    Ok(start == SIGNATURE)
}

pub struct Ole<'a, R> {
    source: Source<'a, R>,
    guard: &'a Guard<'a>,
    limit: u64,
    sector: u64,
    small_sector: u64,
    /// Streams below this size are kept in small sectors.
    small_below: u64,
    next: Vec<u32>,
    next_small: Vec<u32>,
    small: Vec<u8>,
    /// First sector and size of the streams at the top level, by lower-case name.
    streams: HashMap<String, (u32, u64)>,
}

impl<'a, R: Read + Seek> Ole<'a, R> {
    pub fn open(source: Source<'a, R>, limits: &Limits, guard: &'a Guard<'a>) -> Result<Self> {
        if source.size() > limits.office_file_bytes {
            return Err(Reason::TooLarge.into());
        }
        let mut ole = Self {
            source,
            guard,
            limit: MAX_STREAM.min(limits.unpacked_bytes),
            sector: 512,
            small_sector: 64,
            small_below: 4096,
            next: Vec::new(),
            next_small: Vec::new(),
            small: Vec::new(),
            streams: HashMap::new(),
        };
        let header = ole.read_at(0, 512)?;
        let header = Bytes(&header);
        ole.sector = match header.u16(30)? {
            9 => 512,
            12 => 4096,
            _ => return Err(Reason::Damaged.into()),
        };
        if header.u16(32)? != 6 {
            return Err(Reason::Damaged.into());
        }
        ole.small_below = header.u32(56)?.into();
        ole.read_table(header)?;

        let directory = ole.chain(header.u32(48)?, None, MAX_DIRECTORY)?;
        let root_child = ole.read_root(Bytes(&directory), header.u32(60)?)?;
        ole.read_names(Bytes(&directory), root_child)?;
        if ole.has("EncryptedPackage") {
            return Err(Reason::PasswordProtected.into());
        }
        Ok(ole)
    }

    pub fn has(&self, name: &str) -> bool {
        self.streams.contains_key(&name.to_lowercase())
    }

    pub fn stream(&mut self, name: &str) -> Result<Vec<u8>> {
        let &(first, size) = self
            .streams
            .get(&name.to_lowercase())
            .ok_or(Reason::Damaged)?;
        if size > self.limit {
            return Err(Reason::TooLarge.into());
        }
        if size >= self.small_below {
            return self.chain(first, Some(size), self.limit);
        }
        let mut all = Vec::new();
        let mut sector = first;
        while (all.len() as u64) < size {
            let at = u64::from(sector) * self.small_sector;
            let at = usize::try_from(at).map_err(|_| Reason::Damaged)?;
            let rest = self.small.get(at..).ok_or(Reason::Damaged)?;
            all.extend_from_slice(&rest[..rest.len().min(self.small_sector as usize)]);
            if (all.len() as u64) < size {
                sector = *self
                    .next_small
                    .get(sector as usize)
                    .ok_or(Reason::Damaged)?;
            }
        }
        all.truncate(size as usize);
        Ok(all)
    }

    /// Reads up to `length` bytes; fewer at the end of the file.
    fn read_at(&mut self, at: u64, length: u64) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(length as usize);
        self.source
            .seek(SeekFrom::Start(at))
            .and_then(|_| self.source.by_ref().take(length).read_to_end(&mut bytes))
            .map_err(|_| self.guard.explain(Reason::Damaged))?;
        Ok(bytes)
    }

    fn read_sector(&mut self, number: u32) -> Result<Vec<u8>> {
        // The header takes the place of the first sector.
        let bytes = self.read_at((u64::from(number) + 1) * self.sector, self.sector)?;
        if bytes.is_empty() {
            return Err(Reason::Damaged.into());
        }
        Ok(bytes)
    }

    /// The table that names the sector after each sector.
    fn read_table(&mut self, header: Bytes<'_>) -> Result<()> {
        // One table sector covers many sectors. Twice what the file needs is generous, and it also ends
        // circles.
        let most = self.source.size() / self.sector / (self.sector / 4) * 2 + 8;
        let mut places: Vec<u32> = (0..109)
            .map(|index| header.u32(76 + index * 4))
            .collect::<Result<_>>()?;
        let mut more = header.u32(68)?;
        let mut count = 0;
        while more < LAST_SECTOR {
            count += 1;
            if count > most {
                return Err(Reason::Hostile.into());
            }
            let sector = self.read_sector(more)?;
            let sector = Bytes(&sector);
            let last = self.sector as usize - 4;
            for at in (0..last).step_by(4) {
                places.push(sector.u32(at)?);
            }
            more = sector.u32(last)?;
        }
        places.retain(|&place| place < LAST_SECTOR);
        if places.len() as u64 > most {
            return Err(Reason::Hostile.into());
        }
        for place in places {
            let sector = self.read_sector(place)?;
            self.next.extend(numbers(&sector));
        }
        Ok(())
    }

    /// Follows a chain of sectors. Without a `size` it runs to its end mark.
    fn chain(&mut self, first: u32, size: Option<u64>, limit: u64) -> Result<Vec<u8>> {
        if size.is_some_and(|size| size > self.source.size()) {
            return Err(Reason::Damaged.into());
        }
        // Without a size a circle would only end at the limit.
        let limit = limit.min(self.source.size() + self.sector);
        let mut all = Vec::new();
        let mut sector = first;
        while size.map_or(sector < LAST_SECTOR, |size| (all.len() as u64) < size) {
            if sector >= LAST_SECTOR {
                return Err(Reason::Damaged.into());
            }
            let bytes = self.read_sector(sector)?;
            let short = (bytes.len() as u64) < self.sector;
            all.extend_from_slice(&bytes);
            if all.len() as u64 > limit + self.sector {
                return Err(Reason::Damaged.into());
            }
            let done = size.is_some_and(|size| all.len() as u64 >= size);
            if short && !done {
                return Err(Reason::Damaged.into());
            }
            if !done {
                sector = *self.next.get(sector as usize).ok_or(Reason::Damaged)?;
            }
        }
        if let Some(size) = size {
            all.truncate(size as usize);
        }
        Ok(all)
    }

    /// Reads the small sectors, which the first directory entry points to. Returns its child.
    fn read_root(&mut self, directory: Bytes<'_>, small_table: u32) -> Result<u32> {
        let size = u64::from(directory.u32(120)?);
        if size > 0 {
            if size > self.limit {
                return Err(Reason::TooLarge.into());
            }
            self.small = self.chain(directory.u32(116)?, Some(size), self.limit)?;
            let table = self.chain(small_table, None, MAX_STREAM)?;
            self.next_small = numbers(&table).collect();
        }
        directory.u32(76)
    }

    /// Embedded documents have the same stream names further down, so only the top level counts.
    fn read_names(&mut self, directory: Bytes<'_>, first: u32) -> Result<()> {
        let mut seen = HashSet::new();
        let mut waiting = vec![first];
        while let Some(index) = waiting.pop() {
            if index >= LAST_SECTOR || !seen.insert(index) {
                continue;
            }
            let at = (index as usize).checked_mul(128).ok_or(Reason::Damaged)?;
            let entry = Bytes(directory.slice(at, 128)?);
            let length = usize::from(entry.u16(64)?).clamp(2, 64) - 2;
            waiting.extend([entry.u32(68)?, entry.u32(72)?]);
            if entry.u8(66)? == 2 {
                // Only the lower half of the size is reliable, and more would be refused anyway.
                let place = (entry.u32(116)?, entry.u32(120)?.into());
                let name = utf16(entry.slice(0, length)?).to_lowercase();
                self.streams.insert(name, place);
            }
        }
        Ok(())
    }
}

fn numbers(bytes: &[u8]) -> impl Iterator<Item = u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|number| u32::from_le_bytes(*number))
}
