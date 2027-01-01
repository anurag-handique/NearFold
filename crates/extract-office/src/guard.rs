//! Time, cancelling and the amount read, checked wherever bytes come in.

use crate::types::{Limits, Reason};
use std::cell::Cell;
use std::io::{self, Read, Seek, SeekFrom};
use std::time::Instant;

/// Why reading ends early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Enough text has been handed over.
    Full,
    Because(Reason),
}

impl From<Reason> for Stop {
    fn from(reason: Reason) -> Self {
        Self::Because(reason)
    }
}

pub type Result<T> = std::result::Result<T, Stop>;

pub struct Guard<'a> {
    started: Instant,
    limits: &'a Limits,
    cancelled: &'a dyn Fn() -> bool,
    /// The real reason behind an error that had to pass through a library as an I/O error.
    reason: Cell<Option<Reason>>,
    /// Bytes that may still be read from the file. Set only while a ZIP directory is read.
    pub directory_left: Cell<Option<u64>>,
    /// Bytes that may still be unpacked.
    pub unpacked_left: Cell<u64>,
}

impl<'a> Guard<'a> {
    pub fn new(limits: &'a Limits, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            started: Instant::now(),
            limits,
            cancelled,
            reason: Cell::new(None),
            directory_left: Cell::new(None),
            unpacked_left: Cell::new(limits.unpacked_bytes),
        }
    }

    pub fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(self.remember(Reason::Cancelled))
        } else if self.started.elapsed() >= self.limits.time {
            Err(self.remember(Reason::TimedOut))
        } else {
            Ok(())
        }
    }

    fn remember(&self, reason: Reason) -> Stop {
        self.reason.set(Some(reason));
        reason.into()
    }

    /// Turns `reason` into an error that a library will hand back to us.
    pub fn io_error(&self, reason: Reason) -> io::Error {
        self.reason.set(Some(reason));
        io::Error::other(reason)
    }

    /// The reason for a library error: ours if we caused it, otherwise `otherwise`.
    pub fn explain(&self, otherwise: Reason) -> Stop {
        self.reason.get().unwrap_or(otherwise).into()
    }

    /// True when the whole file must stop, and not only the slide or sheet being read.
    pub fn must_stop(&self) -> bool {
        self.reason.get().is_some()
    }
}

const BUFFER: usize = 32 << 10;

/// The file itself. Keeps its buffer when seeking inside it, which ZIP directories do for each entry.
pub struct Source<'a, R> {
    inner: R,
    guard: &'a Guard<'a>,
    size: u64,
    /// How much is read at once.
    step: usize,
    buffer: Vec<u8>,
    /// Where `buffer` starts in the file.
    start: u64,
    position: u64,
}

impl<'a, R: Read + Seek> Source<'a, R> {
    pub fn new(mut inner: R, guard: &'a Guard<'a>) -> Result<Self> {
        let size = inner
            .seek(SeekFrom::End(0))
            .map_err(|_| Reason::Unreadable)?;
        Ok(Self {
            inner,
            guard,
            size,
            step: BUFFER,
            buffer: Vec::new(),
            start: 0,
            position: 0,
        })
    }

    pub fn with_step(self, step: usize) -> Self {
        Self { step, ..self }
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    fn fill(&mut self) -> io::Result<()> {
        self.guard
            .check()
            .map_err(|_| self.guard.explain_io(Reason::Internal))?;
        self.buffer.resize(self.step, 0);
        self.start = self.position;
        let result = self
            .inner
            .seek(SeekFrom::Start(self.position))
            .and_then(|_| {
                loop {
                    match self.inner.read(&mut self.buffer) {
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        other => return other,
                    }
                }
            });
        let count = match result {
            Ok(count) => count,
            Err(_) => {
                self.buffer.clear();
                return Err(self.guard.io_error(Reason::Unreadable));
            }
        };
        self.buffer.truncate(count);
        if let Some(left) = self.guard.directory_left.get() {
            match left.checked_sub(count as u64) {
                Some(left) => self.guard.directory_left.set(Some(left)),
                None => return Err(self.guard.io_error(Reason::TooManyEntries)),
            }
        }
        Ok(())
    }
}

impl Guard<'_> {
    fn explain_io(&self, otherwise: Reason) -> io::Error {
        self.io_error(self.reason.get().unwrap_or(otherwise))
    }
}

impl<R: Read + Seek> Read for Source<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let buffered = |source: &Self| {
            let offset = source.position.checked_sub(source.start)?;
            let offset = usize::try_from(offset).ok()?;
            (offset < source.buffer.len()).then_some(offset)
        };
        let offset = match buffered(self) {
            Some(offset) => offset,
            None => {
                self.fill()?;
                0
            }
        };
        let available = &self.buffer[offset..];
        let count = available.len().min(out.len());
        out[..count].copy_from_slice(&available[..count]);
        self.position += count as u64;
        Ok(count)
    }
}

impl<R> Seek for Source<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.size.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

/// Counts what comes out of one packed item, whatever size the file claims for it.
pub struct Unpacked<'a, R> {
    pub inner: R,
    pub guard: &'a Guard<'a>,
    pub packed: u64,
    pub count: u64,
    pub limit: u64,
}

/// Real Office XML packs to a few hundredths of its size at best; the format allows about 1 to 1030.
const MAX_RATIO: u64 = 300;
/// Small items may pack better than that without harm.
const RATIO_FROM: u64 = 16 << 20;

impl<R: Read> Read for Unpacked<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(out)?;
        self.count += count as u64;
        let left = self.guard.unpacked_left.get().checked_sub(count as u64);
        let Some(left) = left.filter(|_| self.count <= self.limit) else {
            return Err(self.guard.io_error(Reason::TooLarge));
        };
        self.guard.unpacked_left.set(left);
        if self.count > RATIO_FROM && self.count / MAX_RATIO > self.packed {
            return Err(self.guard.io_error(Reason::SuspiciousCompression));
        }
        Ok(count)
    }
}
