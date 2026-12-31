//! The file, with every limit checked wherever bytes come in.

use crate::{Limits, Reason};
use std::cell::Cell;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::time::Instant;

pub type Result<T> = std::result::Result<T, Reason>;

/// Small, because these files are read in many places far apart.
const BUFFER: u64 = 4 << 10;
/// Text and small descriptions. Nothing larger is ever held in memory at once, except by ID3 and Ogg,
/// which have limits of their own.
pub const MAX_PIECE: usize = 64 << 10;

pub struct Guard<'a> {
    pub limits: &'a Limits,
    started: Instant,
    cancelled: &'a dyn Fn() -> bool,
    bytes_left: Cell<u64>,
    steps_left: Cell<u64>,
}

impl<'a> Guard<'a> {
    pub fn new(limits: &'a Limits, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            limits,
            started: Instant::now(),
            cancelled,
            bytes_left: Cell::new(limits.read_bytes),
            steps_left: Cell::new(limits.steps),
        }
    }

    fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(Reason::Cancelled)
        } else if self.started.elapsed() >= self.limits.time {
            Err(Reason::TimedOut)
        } else {
            Ok(())
        }
    }

    fn spend(left: &Cell<u64>, count: u64) -> Result<()> {
        left.set(
            left.get()
                .checked_sub(count)
                .ok_or(Reason::TooManyEntries)?,
        );
        Ok(())
    }
}

/// Reading by position, so that no reader can lose its place.
pub struct Input<'a, R> {
    inner: R,
    pub guard: &'a Guard<'a>,
    pub size: u64,
    buffer: Vec<u8>,
    /// Where `buffer` starts in the file.
    start: u64,
}

impl<'a, R: Read + Seek> Input<'a, R> {
    pub fn new(mut inner: R, guard: &'a Guard<'a>) -> Result<Self> {
        guard.check()?;
        let size = inner
            .seek(SeekFrom::End(0))
            .map_err(|_| Reason::Unreadable)?;
        Ok(Self {
            inner,
            guard,
            size,
            buffer: Vec::new(),
            start: 0,
        })
    }

    pub fn limits(&self) -> &'a Limits {
        self.guard.limits
    }

    /// Bytes outside the file count as damage.
    fn fill(&mut self, at: u64, out: &mut [u8]) -> Result<()> {
        Guard::spend(&self.guard.steps_left, 1)?;
        let end = at.checked_add(out.len() as u64).ok_or(Reason::Damaged)?;
        if end > self.size {
            return Err(Reason::Damaged);
        }
        let mut done = 0;
        while done < out.len() {
            let position = at + done as u64;
            let offset = match position.checked_sub(self.start) {
                Some(offset) if offset < self.buffer.len() as u64 => offset as usize,
                _ => {
                    self.load(position, (out.len() - done) as u64)?;
                    0
                }
            };
            let count = (out.len() - done).min(self.buffer.len() - offset);
            out[done..done + count].copy_from_slice(&self.buffer[offset..offset + count]);
            done += count;
        }
        Ok(())
    }

    fn load(&mut self, position: u64, wanted: u64) -> Result<()> {
        self.guard.check()?;
        let count = wanted.max(BUFFER).min(self.size - position);
        Guard::spend(&self.guard.bytes_left, count)?;
        self.start = position;
        self.buffer.clear();
        self.inner
            .seek(SeekFrom::Start(position))
            .map_err(|_| Reason::Unreadable)?;
        self.buffer.resize(count as usize, 0);
        if let Err(error) = self.inner.read_exact(&mut self.buffer) {
            self.buffer.clear();
            return Err(match error.kind() {
                // The file became shorter while it was read.
                ErrorKind::UnexpectedEof => Reason::Damaged,
                _ => Reason::Unreadable,
            });
        }
        Ok(())
    }

    pub fn bytes<const N: usize>(&mut self, at: u64) -> Result<[u8; N]> {
        let mut out = [0; N];
        self.fill(at, &mut out)?;
        Ok(out)
    }

    /// `count` bytes, or fewer if that is more than `most`.
    pub fn piece(&mut self, at: u64, count: u64, most: usize) -> Result<Vec<u8>> {
        let count = usize::try_from(count).map_or(most, |count| count.min(most));
        if at
            .checked_add(count as u64)
            .is_none_or(|end| end > self.size)
        {
            return Err(Reason::Damaged);
        }
        let mut out = vec![0; count];
        self.fill(at, &mut out)?;
        Ok(out)
    }

    pub fn be16(&mut self, at: u64) -> Result<u32> {
        self.bytes(at).map(u16::from_be_bytes).map(u32::from)
    }

    pub fn be32(&mut self, at: u64) -> Result<u32> {
        self.bytes(at).map(u32::from_be_bytes)
    }

    pub fn be64(&mut self, at: u64) -> Result<u64> {
        self.bytes(at).map(u64::from_be_bytes)
    }

    pub fn le16(&mut self, at: u64) -> Result<u32> {
        self.bytes(at).map(u16::from_le_bytes).map(u32::from)
    }

    pub fn le32(&mut self, at: u64) -> Result<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    pub fn le64(&mut self, at: u64) -> Result<u64> {
        self.bytes(at).map(u64::from_le_bytes)
    }
}
