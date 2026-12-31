#![allow(dead_code)] // Each test file uses its own part of this.

use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub fn zip(items: &[(&str, &[u8])]) -> Vec<u8> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in items {
        if name.ends_with('/') {
            writer.add_directory(*name, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
    }
    writer.finish().unwrap().into_inner()
}

/// The position of the last `what` in `bytes`. The directory comes after the data.
pub fn last(bytes: &[u8], what: &[u8]) -> usize {
    bytes.windows(what.len()).rposition(|w| w == what).unwrap()
}

pub fn first(bytes: &[u8], what: &[u8]) -> usize {
    bytes.windows(what.len()).position(|w| w == what).unwrap()
}

/// Changes the size that the only item claims, in both of its headers.
pub fn claim(bytes: &mut [u8], size: u32) {
    let local = first(bytes, b"PK\x03\x04") + 22;
    let central = last(bytes, b"PK\x01\x02") + 24;
    for at in [local, central] {
        bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
    }
}
