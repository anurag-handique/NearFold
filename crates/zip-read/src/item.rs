//! Walks the items of a ZIP together with the list that was checked before, and unpacks single ones.

use crate::guard::{Guard, Source, Stop};
use crate::types::{Limits, Reason};
use nearfold_extract_office::{ZipEntry, list_zip};
use std::io::{Read, Seek};
use zip::CompressionMethod;
use zip::read::{ZipFileEntry, ZipReadOptions};
use zip::result::ZipError;
// Marked unstable by the crate, so its version is fixed. The stable reader hides items that share a name.
use zip::unstable::read::ZipIterable;

pub fn reason(stop: Stop) -> Reason {
    match stop {
        Stop::Because(reason) => reason,
        Stop::Full => Reason::TooLarge,
    }
}

/// The checked list, after which the same `input` can be opened with [`Items::open`].
pub fn list(
    input: &mut (impl Read + Seek),
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ZipEntry>, Reason> {
    Ok(list_zip(input, limits, cancelled)?.entries)
}

pub struct Items<'a, R> {
    zip: ZipIterable<Source<'a, R>>,
    guard: &'a Guard<'a>,
}

impl<'a, R: Read + Seek> Items<'a, R> {
    pub fn open(input: R, guard: &'a Guard<'a>) -> Result<Self, Reason> {
        let source = Source::new(input, guard).map_err(reason)?;
        let zip = ZipIterable::try_new(source, Default::default())
            .map_err(|_| reason(guard.explain(Reason::Damaged)))?;
        Ok(Self { zip, guard })
    }

    /// Calls `each` with every item in the order of `entries`. Fails if the file is no longer the one that
    /// was listed.
    pub fn walk(
        &mut self,
        entries: &[ZipEntry],
        mut each: impl FnMut(usize, &ZipEntry, Packed<'_, 'a, R>) -> Result<Next, Reason>,
    ) -> Result<(), Reason> {
        let guard = self.guard;
        let damaged = |_| reason(guard.explain(Reason::Damaged));
        let files = self.zip.files().map_err(damaged)?;
        if files.len() != entries.len() {
            return Err(Reason::Damaged);
        }
        for (number, entry) in entries.iter().enumerate() {
            guard.check().map_err(reason)?;
            let item = files.next().ok_or(Reason::Damaged)?.map_err(damaged)?;
            if (item.size(), item.compressed_size()) != (entry.size, entry.packed) {
                return Err(Reason::Damaged);
            }
            let packed = Packed {
                item,
                source: files.reader_mut(),
                guard,
            };
            if each(number, entry, packed)? == Next::Stop {
                break;
            }
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq)]
pub enum Next {
    Go,
    Stop,
}

/// Why one item was not unpacked.
pub enum Broken<E> {
    /// Costs only this item.
    Item(Reason),
    /// The whole file must stop: cancelled, out of time, or unreadable.
    File(Reason),
    /// `write` failed.
    Write(E),
}

pub struct Packed<'i, 'a, R> {
    item: ZipFileEntry<'static>,
    source: &'i mut Source<'a, R>,
    guard: &'a Guard<'a>,
}

impl<R: Read + Seek> Packed<'_, '_, R> {
    /// Unpacks the item and hands it to `write` in pieces. What was written before an error is worthless.
    pub fn unpack<E>(self, write: &mut dyn FnMut(&[u8]) -> Result<(), E>) -> Result<(), Broken<E>> {
        let Self {
            item,
            source,
            guard,
        } = self;
        // Of a ZIP error, or ours if we caused it.
        let broken = |reason: Reason| match guard.explain(reason) {
            Stop::Because(real) if guard.must_stop() => Broken::File(real),
            _ => Broken::Item(reason),
        };
        if item.encrypted() {
            return Err(Broken::Item(Reason::PasswordProtected));
        }
        if !matches!(
            item.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(Broken::Item(Reason::Unsupported));
        }
        let claimed = item.size();
        let options = ZipReadOptions::new().enforce_header_consistency(true);
        let mut file =
            item.with_reader(source, options)
                .map_err(|error| match error {
                    ZipError::UnsupportedArchive(_)
                    | ZipError::CompressionMethodNotSupported(_) => broken(Reason::Unsupported),
                    _ => broken(Reason::Damaged),
                })?;
        let mut buffer = vec![0; 64 << 10];
        let mut count = 0;
        loop {
            guard.check().map_err(|stop| Broken::File(reason(stop)))?;
            // The checksum is compared at the end, and then this fails.
            let length = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(length) => length,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(broken(Reason::Damaged)),
            };
            count += length as u64;
            // The ZIP library stops there as well, but this must not depend on it.
            if count > claimed {
                return Err(Broken::Item(Reason::Damaged));
            }
            write(&buffer[..length]).map_err(Broken::Write)?;
        }
        if count == claimed {
            Ok(())
        } else {
            Err(Broken::Item(Reason::Damaged))
        }
    }
}
