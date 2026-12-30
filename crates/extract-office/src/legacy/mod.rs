//! The Office formats before 2007: `.doc`, `.xls` and `.ppt`, written since Office 97.
//!
//! They are binary, so every number in them is checked before it is used as a position or a length.
//! Macros and embedded files sit in other streams of the same container and are never read.

mod excel;
mod ole;
mod powerpoint;
mod word;

pub use excel::read as excel;
pub use ole::{Ole, is_ole};
pub use powerpoint::read as powerpoint;
pub use word::read as word;

use crate::guard::Result;
use crate::types::Reason;

/// Bytes read in little-endian order, with an error instead of a panic outside their end.
#[derive(Clone, Copy)]
struct Bytes<'b>(&'b [u8]);

impl<'b> Bytes<'b> {
    fn slice(self, at: usize, length: usize) -> Result<&'b [u8]> {
        let end = at.checked_add(length).ok_or(Reason::Damaged)?;
        Ok(self.0.get(at..end).ok_or(Reason::Damaged)?)
    }

    fn u8(self, at: usize) -> Result<u8> {
        Ok(self.slice(at, 1)?[0])
    }

    fn u16(self, at: usize) -> Result<u16> {
        let bytes = self.slice(at, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(self, at: usize) -> Result<u32> {
        let bytes = self.slice(at, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A `u32` that is a position or a length.
    fn size(self, at: usize) -> Result<usize> {
        Ok(self.u32(at)? as usize)
    }

    fn f64(self, at: usize) -> Result<f64> {
        let bytes = self.slice(at, 8)?;
        Ok(f64::from_bits(u64::from_le_bytes(
            bytes.try_into().map_err(|_| Reason::Damaged)?,
        )))
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair));
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Text stored as the lower halves of UTF-16 units.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}
