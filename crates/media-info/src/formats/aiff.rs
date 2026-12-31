//! AIFF and AIFF-C: like WAV, with the highest byte first.

use super::id3;
use crate::input::{Input, MAX_PIECE, Result};
use crate::types::{Tag, duration};
use crate::{MediaInfo, Reason, text};
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let mut found = false;
    let mut at = 12;
    while input.size.saturating_sub(at) >= 8 {
        let (name, size) = (input.bytes::<4>(at)?, u64::from(input.be32(at + 4)?));
        let (start, end) = (at + 8, at + 8 + size);
        if &name == b"COMM" {
            found = true;
            let channels = input.be16(start)?;
            let frames = u64::from(input.be32(start + 2)?);
            let rate = extended(input.bytes(start + 8)?);
            let codec = if &input.bytes::<4>(8)? == b"AIFC" {
                match &input.bytes::<4>(start + 18)? {
                    b"NONE" | b"sowt" | b"twos" | b"fl32" | b"FL32" | b"fl64" | b"FL64" => {
                        Some("PCM")
                    }
                    b"alaw" | b"ALAW" => Some("A-law"),
                    b"ulaw" | b"ULAW" => Some("µ-law"),
                    _ => None,
                }
            } else {
                Some("PCM")
            };
            info.add_audio(codec, channels, rate, input.limits());
            info.duration = duration(frames, u64::from(rate));
        }
        if end > input.size {
            return Err(Reason::Damaged);
        }
        match &name {
            b"NAME" | b"AUTH" => {
                let bytes = input.piece(start, size, MAX_PIECE)?;
                let tag = match &name {
                    b"NAME" => Tag::Title,
                    _ => Tag::Artist,
                };
                info.tag(tag, &text::unmarked(&bytes), input.limits());
            }
            b"ID3 " | b"id3 " => {
                id3::read(input, start, info)?;
            }
            _ => {}
        }
        at = end + end % 2;
    }
    if found { Ok(()) } else { Err(Reason::Damaged) }
}

/// The whole part of a number in the 80-bit format of the first Apple computers. 0 if it does not fit.
fn extended(bytes: [u8; 10]) -> u32 {
    let [a, b, digits @ ..] = bytes;
    let power = u32::from(u16::from_be_bytes([a, b]));
    match (16_383 + 63_u32).checked_sub(power) {
        Some(shift @ 32..64) => (u64::from_be_bytes(digits) >> shift) as u32,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_rates() {
        assert_eq!(extended([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]), 44_100);
        assert_eq!(extended([0x40, 0x0b, 0xfa, 0, 0, 0, 0, 0, 0, 0]), 8000);
        for bytes in [[0; 10], [0xff; 10], [0x7f; 10]] {
            assert_eq!(extended(bytes), 0);
        }
    }
}
