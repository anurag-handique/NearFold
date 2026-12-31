//! MP4 and QuickTime: boxes inside boxes, each with a size and a four-letter name.

use super::video_codec;
use crate::input::{Input, MAX_PIECE, Result};
use crate::types::{Tag, duration};
use crate::{Codec, Format, MediaInfo, Reason, text};
use std::io::{Read, Seek};

/// What a box holds, without its size and name.
#[derive(Clone, Copy)]
struct Box {
    name: [u8; 4],
    start: u64,
    end: u64,
    /// It says it is longer than what holds it.
    cut: bool,
}

/// Pictures in the same container, such as HEIC and AVIF.
const PICTURES: [&[u8; 4]; 7] = [
    b"heic", b"heix", b"heim", b"heis", b"mif1", b"avif", b"avis",
];

pub fn recognise<R: Read + Seek>(input: &mut Input<'_, R>) -> Result<Option<Format>> {
    if input.size < 12 {
        return Ok(None);
    }
    let (size, name, brand) = (input.be32(0)?, input.bytes(4)?, input.bytes::<4>(8)?);
    Ok(match &name {
        b"ftyp" if PICTURES.contains(&&brand) => return Err(Reason::Unsupported),
        b"ftyp" if &brand == b"qt  " => Some(Format::QuickTime),
        b"ftyp" => Some(Format::Mp4),
        // Old QuickTime files have no such first box.
        b"moov" | b"mdat" | b"wide" | b"free" | b"skip" if size == 1 || size >= 8 => {
            Some(Format::QuickTime)
        }
        _ => None,
    })
}

fn next<R: Read + Seek>(input: &mut Input<'_, R>, at: u64, limit: u64) -> Result<Option<Box>> {
    // Fewer than 8 bytes are padding.
    if limit.saturating_sub(at) < 8 {
        return Ok(None);
    }
    let (size, name) = (input.be32(at)?, input.bytes(at + 4)?);
    let (header, size) = match size {
        0 => (8, limit - at),
        1 => (16, input.be64(at + 8)?),
        size => (8, u64::from(size)),
    };
    if size < header {
        return Err(Reason::Damaged);
    }
    let end = at.saturating_add(size);
    Ok(Some(Box {
        name,
        start: (at + header).min(limit),
        end: end.min(limit),
        cut: end > limit,
    }))
}

/// Calls `each` for every box between two places.
fn boxes<R: Read + Seek>(
    input: &mut Input<'_, R>,
    (mut at, limit): (u64, u64),
    each: &mut dyn FnMut(&mut Input<'_, R>, Box) -> Result<()>,
) -> Result<()> {
    while let Some(found) = next(input, at, limit)? {
        each(input, found)?;
        if found.cut {
            return Err(Reason::Damaged);
        }
        at = found.end;
    }
    Ok(())
}

fn child<R: Read + Seek>(
    input: &mut Input<'_, R>,
    (mut at, limit): (u64, u64),
    name: &[u8; 4],
) -> Result<Option<Box>> {
    while let Some(found) = next(input, at, limit)? {
        if &found.name == name {
            return Ok(Some(found));
        }
        at = found.end;
    }
    Ok(None)
}

impl Box {
    fn inside(self) -> (u64, u64) {
        (self.start, self.end)
    }
}

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let mut found = false;
    let end = input.size;
    let mut at = 0;
    while let Some(item) = next(input, at, end)? {
        if &item.name == b"moov" && !found {
            found = true;
            movie(input, item, info)?;
        }
        if item.cut {
            return Err(Reason::Damaged);
        }
        // Thousands of small parts can follow, which say nothing about the whole.
        if &item.name == b"moof" && found {
            break;
        }
        at = item.end;
    }
    // Without it nothing is known. It is often at the end, where a cut-off download loses it.
    if found { Ok(()) } else { Err(Reason::Damaged) }
}

fn movie<R: Read + Seek>(input: &mut Input<'_, R>, movie: Box, info: &mut MediaInfo) -> Result<()> {
    let mut longest_track = None;
    let mut fragments = None;
    boxes(input, movie.inside(), &mut |input, item| {
        match &item.name {
            b"mvhd" => info.duration = time(input, item)?.1,
            b"trak" => longest_track = longest_track.max(track(input, item, info)?),
            b"mvex" => {
                if let Some(header) = child(input, item.inside(), b"mehd")? {
                    let long = input.bytes::<1>(header.start)? == [1];
                    fragments = Some(match long {
                        true => input.be64(header.start + 4)?,
                        false => u64::from(input.be32(header.start + 4)?),
                    });
                }
            }
            b"udta" => user_data(input, item, info)?,
            b"meta" => meta(input, item, info)?,
            _ => {}
        }
        Ok(())
    })?;
    if info.duration.is_none()
        && let Some(count) = fragments
        && let Some(header) = child(input, movie.inside(), b"mvhd")?
    {
        let (scale, _) = time(input, header)?;
        info.duration = duration(count, u64::from(scale));
    }
    info.duration = info.duration.or(longest_track);
    Ok(())
}

/// Units per second and duration, which `mvhd` and `mdhd` keep in the same places.
fn time<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Box,
) -> Result<(u32, Option<std::time::Duration>)> {
    let long = input.bytes::<1>(item.start)? == [1];
    let (scale, count) = match long {
        true => {
            let count = input.be64(item.start + 24)?;
            (
                input.be32(item.start + 20)?,
                (count != u64::MAX).then_some(count),
            )
        }
        false => {
            let count = input.be32(item.start + 16)?;
            let known = (count != u32::MAX).then_some(u64::from(count));
            (input.be32(item.start + 12)?, known)
        }
    };
    let found = count.and_then(|count| duration(count, u64::from(scale)));
    Ok((scale, found))
}

fn track<R: Read + Seek>(
    input: &mut Input<'_, R>,
    track: Box,
    info: &mut MediaInfo,
) -> Result<Option<std::time::Duration>> {
    let Some(media) = child(input, track.inside(), b"mdia")? else {
        return Ok(None);
    };
    let Some(handler) = child(input, media.inside(), b"hdlr")? else {
        return Ok(None);
    };
    let kind = input.bytes::<4>(handler.start + 8)?;
    if !matches!(&kind, b"vide" | b"soun") {
        return Ok(None);
    }
    let (scale, length) = match child(input, media.inside(), b"mdhd")? {
        Some(header) => time(input, header)?,
        None => (0, None),
    };
    let mut entry = Some(media);
    for name in [b"minf", b"stbl", b"stsd"] {
        entry = match entry {
            Some(outer) => child(input, outer.inside(), name)?,
            None => None,
        };
    }
    // After the version and the number of entries. The first one describes the track.
    let entry = match entry {
        Some(list) => next(input, list.start + 8, list.end)?,
        None => None,
    };
    if &kind == b"vide" {
        let (mut width, mut height) = (0, 0);
        let mut codec = None;
        if let Some(entry) = entry {
            codec = video_codec(entry.name);
            (width, height) = (input.be16(entry.start + 24)?, input.be16(entry.start + 26)?);
        }
        if let Some(header) = child(input, track.inside(), b"tkhd")? {
            let long = input.bytes::<1>(header.start)? == [1];
            let matrix = header.start + if long { 52 } else { 40 };
            if width == 0 || height == 0 {
                (width, height) = (
                    input.be32(matrix + 36)? >> 16,
                    input.be32(matrix + 40)? >> 16,
                );
            }
            // The picture is stored on its side and turned when it is shown.
            let [a, b, c, d] = [
                input.be32(matrix)?,
                input.be32(matrix + 4)?,
                input.be32(matrix + 12)?,
                input.be32(matrix + 16)?,
            ];
            if a == 0 && d == 0 && b != 0 && c != 0 {
                (width, height) = (height, width);
            }
        }
        info.add_video(codec, width, height, input.limits());
    } else {
        let (mut codec, mut channels, mut rate) = (None, 0, 0);
        if let Some(entry) = entry {
            (codec, channels, rate) = sound(input, entry)?;
        }
        // For sound, the units of time are almost always the samples.
        let rate = if rate == 0 { scale } else { rate };
        info.add_audio(codec, channels, rate, input.limits());
    }
    Ok(length)
}

fn sound<R: Read + Seek>(input: &mut Input<'_, R>, entry: Box) -> Result<(Codec, u32, u32)> {
    let version = input.be16(entry.start + 8)?;
    let (mut channels, mut rate) = (
        input.be16(entry.start + 16)?,
        input.be32(entry.start + 24)? >> 16,
    );
    let children = match version {
        1 => entry.start + 44,
        2 => {
            let exact = f64::from_be_bytes(input.bytes(entry.start + 32)?);
            // Out of range becomes 0 or the largest number.
            rate = exact as u32;
            channels = input.be32(entry.start + 40)?;
            entry.start + 64
        }
        _ => entry.start + 28,
    };
    let codec = match &entry.name {
        // Several codecs share this name. A small box inside says which.
        b"mp4a" => {
            let mut inside = (children, entry.end);
            if let Some(wave) = child(input, inside, b"wave").unwrap_or(None) {
                inside = wave.inside();
            }
            match child(input, inside, b"esds").unwrap_or(None) {
                Some(description) => mpeg4_codec(input, description)?,
                None => None,
            }
        }
        b".mp3" => Some("MP3"),
        b"ac-3" => Some("AC-3"),
        b"ec-3" => Some("E-AC-3"),
        b"alac" => Some("ALAC"),
        b"fLaC" => Some("FLAC"),
        b"Opus" => Some("Opus"),
        b"samr" | b"sawb" => Some("AMR"),
        b"lpcm" | b"sowt" | b"twos" | b"in24" | b"in32" | b"fl32" | b"fl64" | b"raw " | b"ipcm"
        | b"fpcm" => Some("PCM"),
        b"alaw" => Some("A-law"),
        b"ulaw" => Some("µ-law"),
        _ => None,
    };
    Ok((codec, channels, rate))
}

/// Three nested descriptions, each with a type, a length of one to four bytes, and content.
fn mpeg4_codec<R: Read + Seek>(input: &mut Input<'_, R>, item: Box) -> Result<Codec> {
    let bytes = input.piece(item.start, item.end - item.start, 64)?;
    let mut rest = bytes.iter().copied().skip(4);
    let mut open = |expected: u8| {
        if rest.next() != Some(expected) {
            return None;
        }
        (0..4).any(|_| rest.next().is_some_and(|byte| byte < 0x80));
        if expected == 3 {
            // Its number, then a byte that says whether more follows.
            let more = rest.nth(2)?;
            if more & 0xe0 != 0 {
                return None;
            }
            return Some(0);
        }
        rest.next()
    };
    Ok(match open(3).and_then(|_| open(4)) {
        Some(0x40 | 0x66..=0x68) => Some("AAC"),
        Some(0x69 | 0x6b) => Some("MP3"),
        Some(0xa5) => Some("AC-3"),
        Some(0xdd) => Some("Vorbis"),
        _ => None,
    })
}

fn tag_of(name: [u8; 4]) -> Option<Tag> {
    Some(match &name {
        b"\xa9nam" => Tag::Title,
        b"\xa9ART" => Tag::Artist,
        b"\xa9alb" => Tag::Album,
        b"aART" => Tag::AlbumArtist,
        b"\xa9day" => Tag::Date,
        b"\xa9gen" => Tag::Genre,
        _ => return None,
    })
}

fn user_data<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Box,
    info: &mut MediaInfo,
) -> Result<()> {
    boxes(input, item.inside(), &mut |input, item| {
        if &item.name == b"meta" {
            return meta(input, item, info);
        }
        // QuickTime's own way: a length, a language and the text.
        if let Some(tag) = tag_of(item.name) {
            let length = u64::from(input.be16(item.start)?);
            let bytes = input.piece(item.start + 4, length, MAX_PIECE)?;
            info.tag(tag, &text::unmarked(&bytes), input.limits());
        }
        Ok(())
    })
}

/// The way of iTunes, which nearly every program uses for MP4.
fn meta<R: Read + Seek>(input: &mut Input<'_, R>, item: Box, info: &mut MediaInfo) -> Result<()> {
    if item.end - item.start < 8 {
        return Ok(());
    }
    // MP4 puts a version first, QuickTime does not.
    let versioned = &input.bytes::<4>(item.start + 4)? != b"hdlr";
    let inside = (item.start + if versioned { 4 } else { 0 }, item.end);
    let Some(list) = child(input, inside, b"ilst")? else {
        return Ok(());
    };
    boxes(input, list.inside(), &mut |input, item| {
        let tag = tag_of(item.name);
        if tag.is_none() && &item.name != b"trkn" {
            return Ok(());
        }
        let Some(data) = child(input, item.inside(), b"data")? else {
            return Ok(());
        };
        // Eight bytes say the type and the language.
        let length = data.end.saturating_sub(data.start + 8);
        let bytes = input.piece(data.start + 8, length, MAX_PIECE)?;
        if let Some(tag) = tag {
            info.tag(tag, &text::unmarked(&bytes), input.limits());
        } else if let [_, _, a, b, c, d, ..] = bytes[..] {
            let (track, of) = (u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]));
            let value = match (track, of) {
                (0, _) => return Ok(()),
                (track, 0) => track.to_string(),
                (track, of) => format!("{track}/{of}"),
            };
            info.tag(Tag::Track, &value, input.limits());
        }
        Ok(())
    })
}
