//! FLAC, and the list of `NAME=value` that it shares with Ogg.

use super::id3;
use crate::input::{Input, Result};
use crate::types::{Tag, duration};
use crate::{MediaInfo, Reason, text};
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    // Some programs put ID3 tags in front.
    let start = id3::read(input, 0, info)?.unwrap_or(0);
    let mut at = start + 4;
    loop {
        let header = input.be32(at)?;
        let (kind, size) = (header >> 24 & 0x7f, u64::from(header & 0xff_ffff));
        let content = at + 4;
        if content + size > input.size {
            return Err(Reason::Damaged);
        }
        match kind {
            0 => stream_info(info, input.bytes(content)?, input.limits()),
            4 => comments(input, content, content + size, info)?,
            _ => {}
        }
        at = content + size;
        if header >> 31 == 1 {
            // Without any sound after it, the file was cut off.
            return if at < input.size {
                Ok(())
            } else {
                Err(Reason::Damaged)
            };
        }
    }
}

/// The first description in every FLAC stream.
pub fn stream_info(info: &mut MediaInfo, bytes: [u8; 34], limits: &crate::Limits) {
    let [.., a, b, c, d, e, f, g, h] = *bytes.first_chunk::<18>().expect("34 is more than 18");
    let packed = u64::from_be_bytes([a, b, c, d, e, f, g, h]);
    let (rate, channels) = ((packed >> 44) as u32, (packed >> 41 & 7) as u32 + 1);
    // 0 samples means that the program did not know.
    info.duration = duration(packed & 0xf_ffff_ffff, u64::from(rate));
    info.add_audio(Some("FLAC"), channels, rate, limits);
}

/// Pictures are entries here too, and can be megabytes. Only the start of each entry is read.
pub fn comments<R: Read + Seek>(
    input: &mut Input<'_, R>,
    start: u64,
    end: u64,
    info: &mut MediaInfo,
) -> Result<()> {
    let mut at = start + 4 + u64::from(input.le32(start)?);
    let count = input.le32(at)?;
    at += 4;
    for _ in 0..count {
        let size = u64::from(input.le32(at)?);
        at += 4;
        if at + size > end {
            return Err(Reason::Damaged);
        }
        let bytes = input.piece(at, size, 4 << 10)?;
        at += size;
        let Some(split) = bytes.iter().position(|&byte| byte == b'=') else {
            continue;
        };
        let tag = match bytes[..split].to_ascii_uppercase().as_slice() {
            b"TITLE" => Tag::Title,
            b"ARTIST" => Tag::Artist,
            b"ALBUM" => Tag::Album,
            b"ALBUMARTIST" | b"ALBUM_ARTIST" => Tag::AlbumArtist,
            b"DATE" | b"YEAR" => Tag::Date,
            b"GENRE" => Tag::Genre,
            b"TRACKNUMBER" | b"TRACK" => Tag::Track,
            _ => continue,
        };
        info.tag(tag, &text::utf8(&bytes[split + 1..]), input.limits());
    }
    Ok(())
}
