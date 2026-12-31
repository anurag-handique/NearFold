//! ID3 tags, versions 2.2 to 2.4 at the start of a file and version 1 at the end.

use crate::input::{Input, MAX_PIECE, Result};
use crate::types::Tag;
use crate::{MediaInfo, Reason, text};
use std::io::{Cursor, Read, Seek};

/// Of a tag that has to be held in memory. Text comes before pictures in most files.
const MAX_HELD: usize = 1 << 20;

/// Reads a tag at `at` and returns where it ends. `None` if there is no tag.
pub fn read<R: Read + Seek>(
    input: &mut Input<'_, R>,
    at: u64,
    info: &mut MediaInfo,
) -> Result<Option<u64>> {
    let Some(tag) = find(input, at)? else {
        return Ok(None);
    };
    let (start, end) = (at + 10, tag.content_end);
    // Before version 2.4, zeros were put into the whole tag so that no part of it looks like sound.
    if tag.flags & 0x80 != 0 && tag.version < 4 {
        let bytes = restore(&input.piece(start, end - start, MAX_HELD)?);
        let size = bytes.len() as u64;
        let mut held = Input::new(Cursor::new(bytes), input.guard)?;
        frames(&mut held, &tag, 0, size, info)?;
    } else {
        frames(input, &tag, start, end, info)?;
    }
    Ok(Some(tag.end))
}

pub struct Found {
    version: u8,
    flags: u8,
    content_end: u64,
    pub end: u64,
}

pub fn find<R: Read + Seek>(input: &mut Input<'_, R>, at: u64) -> Result<Option<Found>> {
    if input.size.saturating_sub(at) < 10 {
        return Ok(None);
    }
    let [b'I', b'D', b'3', version @ 2..=4, _, flags, size @ ..] = input.bytes::<10>(at)? else {
        return Ok(None);
    };
    let Some(size) = seven_bits(size) else {
        return Ok(None);
    };
    let content_end = at + 10 + u64::from(size);
    if content_end > input.size {
        return Err(Reason::Damaged);
    }
    // Version 2.4 can repeat the header at the end.
    let footer = if version == 4 && flags & 0x10 != 0 {
        10
    } else {
        0
    };
    Ok(Some(Found {
        version,
        flags,
        content_end,
        end: content_end + footer,
    }))
}

/// Numbers that use only seven bits of each byte.
fn seven_bits(bytes: [u8; 4]) -> Option<u32> {
    bytes.iter().all(|&byte| byte < 0x80).then(|| {
        bytes
            .iter()
            .fold(0, |sum, &byte| sum << 7 | u32::from(byte))
    })
}

/// Takes out the zero after each 0xFF.
fn restore(bytes: &[u8]) -> Vec<u8> {
    let mut previous = 0;
    bytes
        .iter()
        .copied()
        .filter(|&byte| !(std::mem::replace(&mut previous, byte) == 0xff && byte == 0))
        .collect()
}

fn frames<R: Read + Seek>(
    input: &mut Input<'_, R>,
    tag: &Found,
    start: u64,
    end: u64,
    info: &mut MediaInfo,
) -> Result<()> {
    let mut at = start;
    if tag.flags & 0x40 != 0 {
        // More about the tag itself, which we do not need.
        at += match tag.version {
            3 => 4 + u64::from(input.be32(at)?),
            4 => u64::from(seven_bits(input.bytes(at)?).ok_or(Reason::Damaged)?),
            _ => return Ok(()), // compressed, in a way that was never defined
        };
    }
    let header = if tag.version == 2 { 6 } else { 10 };
    while at + header < end {
        let name: [u8; 4] = input.bytes(at)?;
        // The rest is padding.
        if name[0] == 0 {
            break;
        }
        let (name, size, flags) = match tag.version {
            2 => {
                let [_, _, _, a, b, c] = input.bytes(at)?;
                (&name[..3], u32::from_be_bytes([0, a, b, c]), 0)
            }
            3 => (&name[..], input.be32(at + 4)?, input.be16(at + 8)?),
            _ => {
                let size = seven_bits(input.bytes(at + 4)?).ok_or(Reason::Damaged)?;
                (&name[..], size, input.be16(at + 8)?)
            }
        };
        let content = at + header;
        at = content + u64::from(size);
        if at > end {
            return Err(Reason::Damaged);
        }
        let kind = match name {
            b"TIT2" | b"TT2" => Tag::Title,
            b"TPE1" | b"TP1" => Tag::Artist,
            b"TALB" | b"TAL" => Tag::Album,
            b"TPE2" | b"TP2" => Tag::AlbumArtist,
            b"TDRC" | b"TYER" | b"TYE" => Tag::Date,
            b"TCON" | b"TCO" => Tag::Genre,
            b"TRCK" | b"TRK" => Tag::Track,
            _ => continue,
        };
        let (packed, grouped, zeros, counted) = match tag.version {
            3 => (flags & 0xc0 != 0, flags & 0x20 != 0, false, false),
            4 => (
                flags & 0x0c != 0,
                flags & 0x40 != 0,
                flags & 0x02 != 0,
                flags & 0x01 != 0,
            ),
            _ => (false, false, false, false),
        };
        if packed {
            continue;
        }
        let mut bytes = input.piece(content, u64::from(size), MAX_PIECE)?;
        let extra = usize::from(grouped) + if counted { 4 } else { 0 };
        bytes.drain(..extra.min(bytes.len()));
        if zeros {
            bytes = restore(&bytes);
        }
        let mut value = decode(&bytes);
        if kind == Tag::Genre {
            value = genre(&value);
        }
        info.tag(kind, &value, input.limits());
    }
    Ok(())
}

/// The first byte says the encoding.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0, rest @ ..] => text::latin1(rest),
        [1, 0xff, 0xfe, rest @ ..] => text::utf16(rest, false),
        [1, 0xfe, 0xff, rest @ ..] | [2, rest @ ..] => text::utf16(rest, true),
        [1, rest @ ..] => text::utf16(rest, false),
        [3, rest @ ..] => text::utf8(rest),
        _ => String::new(),
    }
}

/// Old tags write a number, as `17` or `(17)`, for a genre from a fixed list.
fn genre(value: &str) -> String {
    let inside = value
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .map_or(value, |(number, _)| number);
    let known = inside
        .parse()
        .ok()
        .and_then(|number: usize| GENRES.get(number));
    known.map_or_else(|| value.to_owned(), |&name| name.to_owned())
}

/// The last 128 bytes of older files. Returns whether they are such a tag.
pub fn read_old<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<bool> {
    let Some(at) = input.size.checked_sub(128) else {
        return Ok(false);
    };
    let bytes = input.bytes::<128>(at)?;
    if !bytes.starts_with(b"TAG") {
        return Ok(false);
    }
    for (tag, start, end) in [
        (Tag::Title, 3, 33),
        (Tag::Artist, 33, 63),
        (Tag::Album, 63, 93),
        (Tag::Date, 93, 97),
    ] {
        info.tag(tag, &text::unmarked(&bytes[start..end]), input.limits());
    }
    // Version 1.1 took two bytes of the comment for the track number.
    if bytes[125] == 0 && bytes[126] != 0 {
        info.tag(Tag::Track, &bytes[126].to_string(), input.limits());
    }
    if let Some(name) = GENRES.get(usize::from(bytes[127])) {
        info.tag(Tag::Genre, name, input.limits());
    }
    Ok(true)
}

/// The list of ID3 version 1. Later additions by other programs are left out.
const GENRES: [&str; 80] = [
    "Blues",
    "Classic Rock",
    "Country",
    "Dance",
    "Disco",
    "Funk",
    "Grunge",
    "Hip-Hop",
    "Jazz",
    "Metal",
    "New Age",
    "Oldies",
    "Other",
    "Pop",
    "R&B",
    "Rap",
    "Reggae",
    "Rock",
    "Techno",
    "Industrial",
    "Alternative",
    "Ska",
    "Death Metal",
    "Pranks",
    "Soundtrack",
    "Euro-Techno",
    "Ambient",
    "Trip-Hop",
    "Vocal",
    "Jazz+Funk",
    "Fusion",
    "Trance",
    "Classical",
    "Instrumental",
    "Acid",
    "House",
    "Game",
    "Sound Clip",
    "Gospel",
    "Noise",
    "Alternative Rock",
    "Bass",
    "Soul",
    "Punk",
    "Space",
    "Meditative",
    "Instrumental Pop",
    "Instrumental Rock",
    "Ethnic",
    "Gothic",
    "Darkwave",
    "Techno-Industrial",
    "Electronic",
    "Pop-Folk",
    "Eurodance",
    "Dream",
    "Southern Rock",
    "Comedy",
    "Cult",
    "Gangsta",
    "Top 40",
    "Christian Rap",
    "Pop/Funk",
    "Jungle",
    "Native American",
    "Cabaret",
    "New Wave",
    "Psychedelic",
    "Rave",
    "Showtunes",
    "Trailer",
    "Lo-Fi",
    "Tribal",
    "Acid Punk",
    "Acid Jazz",
    "Polka",
    "Retro",
    "Musical",
    "Rock & Roll",
    "Hard Rock",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_are_named() {
        for value in ["17", "(17)", "(17)Rock"] {
            assert_eq!(genre(value), "Rock");
        }
        for value in ["Khayal", "(200)", "(", "(x) y"] {
            assert_eq!(genre(value), value);
        }
    }

    #[test]
    fn added_zeros_are_taken_out() {
        assert_eq!(
            restore(&[0xff, 0, 0xfe, 0, 0xff, 0, 0]),
            [0xff, 0xfe, 0, 0xff, 0]
        );
    }
}
