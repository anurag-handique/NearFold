//! Windows Media: objects with a 16-byte number and a size.

use super::{video_codec, wave_codec};
use crate::input::{Input, MAX_PIECE, Result};
use crate::types::Tag;
use crate::{MediaInfo, Reason, text, types};
use std::io::{Read, Seek};

pub const HEADER: [u8; 16] = *b"\x30\x26\xb2\x75\x8e\x66\xcf\x11\xa6\xd9\x00\xaa\x00\x62\xce\x6c";
const FILE: [u8; 16] = *b"\xa1\xdc\xab\x8c\x47\xa9\xcf\x11\x8e\xe4\x00\xc0\x0c\x20\x53\x65";
const STREAM: [u8; 16] = *b"\x91\x07\xdc\xb7\xb7\xa9\xcf\x11\x8e\xe6\x00\xc0\x0c\x20\x53\x65";
const DESCRIPTION: [u8; 16] = *b"\x33\x26\xb2\x75\x8e\x66\xcf\x11\xa6\xd9\x00\xaa\x00\x62\xce\x6c";
const MORE: [u8; 16] = *b"\x40\xa4\xd0\xd2\x07\xe3\xd2\x11\x97\xf0\x00\xa0\xc9\x5e\xa8\x50";
const AUDIO: [u8; 16] = *b"\x40\x9e\x69\xf8\x4d\x5b\xcf\x11\xa8\xfd\x00\x80\x5f\x5c\x44\x2b";
const VIDEO: [u8; 16] = *b"\xc0\xef\x19\xbc\x4d\x5b\xcf\x11\xa8\xfd\x00\x80\x5f\x5c\x44\x2b";

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let limit = input.le64(16)?;
    let mut at = 30;
    let mut whole = true;
    while at < limit {
        let (kind, size) = (input.bytes::<16>(at)?, input.le64(at + 16)?);
        let end = at
            .checked_add(size)
            .filter(|&end| end <= limit && size >= 24);
        let end = end.ok_or(Reason::Damaged)?;
        let content = at + 24;
        match kind {
            FILE => {
                // A broadcast that was saved while it ran does not know its length.
                if input.le32(content + 64)? & 1 == 0 {
                    whole = input.le64(content + 16)? <= input.size;
                    let played = input.le64(content + 40)?;
                    let before = input.le64(content + 56)?.saturating_mul(10_000);
                    info.duration = types::duration(played.saturating_sub(before), 10_000_000);
                }
            }
            STREAM => stream(input, content, info)?,
            DESCRIPTION => {
                let title = u64::from(input.le16(content)?);
                let author = u64::from(input.le16(content + 2)?);
                for (tag, start, size) in [
                    (Tag::Title, content + 10, title),
                    (Tag::Artist, content + 10 + title, author),
                ] {
                    let bytes = input.piece(start, size, MAX_PIECE)?;
                    info.tag(tag, &text::utf16(&bytes, false), input.limits());
                }
            }
            MORE => more_tags(input, content, end, info)?,
            _ => {}
        }
        at = end;
    }
    if whole && limit < input.size {
        Ok(())
    } else {
        Err(Reason::Damaged)
    }
}

fn stream<R: Read + Seek>(
    input: &mut Input<'_, R>,
    content: u64,
    info: &mut MediaInfo,
) -> Result<()> {
    let at = content + 54;
    match input.bytes::<16>(content)? {
        AUDIO => {
            let codec = wave_codec(input.le16(at)?);
            let (channels, rate) = (input.le16(at + 2)?, input.le32(at + 4)?);
            info.add_audio(codec, channels, rate, input.limits());
        }
        VIDEO => {
            let (width, height) = (input.le32(at)?, input.le32(at + 4)?);
            let codec = video_codec(input.bytes(at + 27)?);
            info.add_video(codec, width, height, input.limits());
        }
        _ => {}
    }
    Ok(())
}

fn more_tags<R: Read + Seek>(
    input: &mut Input<'_, R>,
    content: u64,
    end: u64,
    info: &mut MediaInfo,
) -> Result<()> {
    let count = input.le16(content)?;
    let mut at = content + 2;
    for _ in 0..count {
        let name_size = u64::from(input.le16(at)?);
        let name = input.piece(at + 2, name_size, MAX_PIECE)?;
        at += 2 + name_size;
        let (kind, size) = (input.le16(at)?, u64::from(input.le16(at + 2)?));
        let start = at + 4;
        at = start + size;
        if at > end {
            return Err(Reason::Damaged);
        }
        let tag = match text::utf16(&name, false).as_str() {
            "WM/AlbumTitle" => Tag::Album,
            "WM/AlbumArtist" => Tag::AlbumArtist,
            "WM/Year" => Tag::Date,
            "WM/Genre" => Tag::Genre,
            "WM/TrackNumber" => Tag::Track,
            _ => continue,
        };
        let value = match kind {
            0 => text::utf16(&input.piece(start, size, MAX_PIECE)?, false),
            3 if size == 4 => input.le32(start)?.to_string(),
            _ => continue,
        };
        info.tag(tag, &value, input.limits());
    }
    Ok(())
}
