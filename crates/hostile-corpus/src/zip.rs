//! Writes ZIP files, including ones that no ordinary program would write.

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::io::Write;

pub const STORED: u16 = 0;
pub const DEFLATED: u16 = 8;
pub const ENCRYPTED: u16 = 1;
const UTF8: u16 = 1 << 11;
const REGULAR: u32 = 0o100_644;
const LINK: u32 = 0o120_777;

/// One item. The numbers are what the file claims, so they can be changed to lie.
#[derive(Clone)]
pub struct Entry {
    pub name: Vec<u8>,
    /// The name in front of the data, if it differs from the one in the directory.
    pub local_name: Option<Vec<u8>>,
    pub method: u16,
    pub flags: u16,
    pub crc: u32,
    pub size: u32,
    pub packed: Vec<u8>,
    pub packed_size: u32,
    pub mode: u32,
    /// Points to the data of the entry before instead of having its own.
    pub shares_data: bool,
}

impl Entry {
    fn from_packed(name: &str, method: u16, packed: Vec<u8>, size: usize, crc: u32) -> Self {
        Self {
            name: name.into(),
            local_name: None,
            method,
            flags: if name.is_ascii() { 0 } else { UTF8 },
            crc,
            size: size as u32,
            packed_size: packed.len() as u32,
            packed,
            mode: REGULAR,
            shares_data: false,
        }
    }

    pub fn stored(name: &str, content: &[u8]) -> Self {
        let mut crc = Crc::new();
        crc.update(content);
        Self::from_packed(name, STORED, content.to_vec(), content.len(), crc.sum())
    }

    pub fn deflated(name: &str, content: &[u8]) -> Self {
        Self::repeated(name, content, b"", 0, b"")
    }

    /// `middle` many times over, without ever holding the result in memory.
    pub fn repeated(name: &str, start: &[u8], middle: &[u8], times: usize, end: &[u8]) -> Self {
        let mut crc = Crc::new();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        let pieces = std::iter::once(start)
            .chain(std::iter::repeat_n(middle, times))
            .chain([end]);
        for piece in pieces {
            crc.update(piece);
            encoder.write_all(piece).expect("memory never fails");
        }
        let packed = encoder.finish().expect("memory never fails");
        let size = start.len() + middle.len() * times + end.len();
        Self::from_packed(name, DEFLATED, packed, size, crc.sum())
    }

    /// A Unix link, whose content is the place it points to.
    pub fn link(name: &str, to: &str) -> Self {
        let mut entry = Self::stored(name, to.as_bytes());
        entry.mode = LINK;
        entry
    }
}

pub fn build(entries: &[Entry]) -> Vec<u8> {
    let (mut out, mut directory, mut offset) = (Vec::new(), Vec::new(), 0);
    for entry in entries {
        let common = |name: &[u8]| {
            let mut fields = Vec::new();
            fields.extend(20u16.to_le_bytes()); // version needed
            fields.extend(entry.flags.to_le_bytes());
            fields.extend(entry.method.to_le_bytes());
            fields.extend([0, 0, 0x21, 0]); // midnight, 1 January 1980
            fields.extend(entry.crc.to_le_bytes());
            fields.extend(entry.packed_size.to_le_bytes());
            fields.extend(entry.size.to_le_bytes());
            fields.extend((name.len() as u16).to_le_bytes());
            fields.extend([0, 0]); // no extra field
            fields
        };
        if !entry.shares_data {
            offset = out.len() as u32;
            let name = entry.local_name.as_ref().unwrap_or(&entry.name);
            out.extend(b"PK\x03\x04");
            out.extend(common(name));
            out.extend(name);
            out.extend(&entry.packed);
        }
        directory.extend(b"PK\x01\x02");
        directory.extend([20, 3]); // made on Unix, so that `mode` counts
        directory.extend(common(&entry.name));
        directory.extend([0; 6]); // comment, disk, internal attributes
        directory.extend((entry.mode << 16).to_le_bytes());
        directory.extend(offset.to_le_bytes());
        directory.extend(&entry.name);
    }
    let start = out.len() as u32;
    out.extend(&directory);
    out.extend(end(entries.len() as u16, directory.len() as u32, start));
    out
}

/// The record that closes a ZIP and says where its directory is.
pub fn end(entries: u16, directory_size: u32, directory_start: u32) -> Vec<u8> {
    let mut out = b"PK\x05\x06\0\0\0\0".to_vec();
    out.extend(entries.to_le_bytes());
    out.extend(entries.to_le_bytes());
    out.extend(directory_size.to_le_bytes());
    out.extend(directory_start.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// Length of what [`end`] returns.
pub const END: usize = 22;
