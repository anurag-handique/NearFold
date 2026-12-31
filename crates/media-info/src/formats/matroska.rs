//! Matroska and WebM: elements inside elements, each with a number, a length and content.

use crate::input::{Input, MAX_PIECE, Result};
use crate::types::{Tag, duration};
use crate::{Codec, Format, MediaInfo, Reason, text};
use std::io::{Read, Seek};
use std::time::Duration;

const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114d_9b74;
const INFO: u32 = 0x1549_a966;
const TRACKS: u32 = 0x1654_ae6b;
const TAGS: u32 = 0x1254_c367;
const CLUSTER: u32 = 0x1f43_b675;

#[derive(Clone, Copy)]
struct Element {
    id: u32,
    start: u64,
    end: u64,
    /// It says it is longer than what holds it.
    cut: bool,
}

fn next<R: Read + Seek>(input: &mut Input<'_, R>, at: u64, limit: u64) -> Result<Option<Element>> {
    if at >= limit {
        return Ok(None);
    }
    let bytes = input.piece(at, limit - at, 12)?;
    // The number of leading zeros says how many bytes there are.
    let long = |first: u8, most: u32| {
        let length = first.leading_zeros() + 1;
        (length <= most).then_some(length as usize)
    };
    let id_length = long(bytes[0], 4).ok_or(Reason::Damaged)?;
    let id = bytes.get(..id_length).ok_or(Reason::Damaged)?;
    let id = id.iter().fold(0, |id, &byte| id << 8 | u32::from(byte));
    let rest = &bytes[id_length..];
    let length = rest.first().and_then(|&first| long(first, 8));
    let number = length.and_then(|length| rest.get(..length));
    let number = number.ok_or(Reason::Damaged)?;
    let bits = 7 * number.len();
    let size = number
        .iter()
        .fold(0, |size, &byte| size << 8 | u64::from(byte))
        & ((1 << bits) - 1);
    let start = at + (id_length + number.len()) as u64;
    // All ones: the program that wrote it did not know the size yet.
    if size == (1 << bits) - 1 {
        if !matches!(id, SEGMENT | CLUSTER) {
            return Err(Reason::Damaged);
        }
        return Ok(Some(Element {
            id,
            start,
            end: limit,
            cut: false,
        }));
    }
    let end = start.saturating_add(size);
    Ok(Some(Element {
        id,
        start,
        end: end.min(limit),
        cut: end > limit,
    }))
}

fn elements<R: Read + Seek>(
    input: &mut Input<'_, R>,
    outer: Element,
    each: &mut dyn FnMut(&mut Input<'_, R>, Element) -> Result<()>,
) -> Result<()> {
    let mut at = outer.start;
    while let Some(found) = next(input, at, outer.end)? {
        if found.cut {
            return Err(Reason::Damaged);
        }
        each(input, found)?;
        at = found.end;
    }
    Ok(())
}

fn whole<R: Read + Seek>(input: &mut Input<'_, R>, item: Element) -> Result<u64> {
    if item.end - item.start > 8 {
        return Err(Reason::Damaged);
    }
    let bytes = input.piece(item.start, item.end - item.start, 8)?;
    Ok(bytes
        .iter()
        .fold(0, |number, &byte| number << 8 | u64::from(byte)))
}

/// A whole number that is used as a small one.
fn small<R: Read + Seek>(input: &mut Input<'_, R>, item: Element) -> Result<u32> {
    whole(input, item).map(|number| u32::try_from(number).unwrap_or(0))
}

fn decimal<R: Read + Seek>(input: &mut Input<'_, R>, item: Element) -> Result<f64> {
    match item.end - item.start {
        4 => input
            .bytes(item.start)
            .map(f32::from_be_bytes)
            .map(f64::from),
        8 => input.bytes(item.start).map(f64::from_be_bytes),
        _ => Err(Reason::Damaged),
    }
}

fn string<R: Read + Seek>(input: &mut Input<'_, R>, item: Element) -> Result<String> {
    let bytes = input.piece(item.start, item.end - item.start, MAX_PIECE)?;
    Ok(text::utf8(&bytes))
}

pub fn recognise<R: Read + Seek>(input: &mut Input<'_, R>) -> Result<Format> {
    let size = input.size;
    let header = next(input, 0, size)?.ok_or(Reason::Damaged)?;
    let mut kind = String::new();
    elements(input, header, &mut |input, item| {
        if item.id == 0x4282 {
            kind = string(input, item)?;
        }
        Ok(())
    })?;
    match kind.as_str() {
        "webm" => Ok(Format::WebM),
        "matroska" => Ok(Format::Matroska),
        _ => Err(Reason::Unsupported),
    }
}

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let size = input.size;
    let header = next(input, 0, size)?.ok_or(Reason::Damaged)?;
    let segment = next(input, header.end, size)?
        .filter(|segment| segment.id == SEGMENT)
        .ok_or(Reason::Damaged)?;

    // Everything up to the first pictures and sound. The index at the start says where the rest is,
    // so that a long film is not walked through from end to end.
    let mut index = Vec::new();
    let mut done = Vec::new();
    let mut at = segment.start;
    while let Some(item) = next(input, at, segment.end)? {
        if item.id == CLUSTER {
            break;
        }
        if item.id == SEEK_HEAD {
            seek_head(input, item, &mut index)?;
        } else {
            part(input, item, info, &mut done)?;
        }
        at = item.end;
    }
    for position in index {
        let found = segment.start.checked_add(position);
        let at = found
            .filter(|&at| at < segment.end)
            .ok_or(Reason::Damaged)?;
        if let Some(item) = next(input, at, segment.end)? {
            part(input, item, info, &mut done)?;
        }
    }
    if segment.cut {
        return Err(Reason::Damaged);
    }
    Ok(())
}

fn part<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Element,
    info: &mut MediaInfo,
    done: &mut Vec<u32>,
) -> Result<()> {
    if !matches!(item.id, INFO | TRACKS | TAGS) || done.contains(&item.id) {
        return Ok(());
    }
    if item.cut {
        return Err(Reason::Damaged);
    }
    done.push(item.id);
    match item.id {
        INFO => general(input, item, info),
        TRACKS => elements(input, item, &mut |input, item| match item.id {
            0xae => track(input, item, info),
            _ => Ok(()),
        }),
        _ => elements(input, item, &mut |input, item| match item.id {
            0x7373 => tag(input, item, info),
            _ => Ok(()),
        }),
    }
}

/// The places of the parts we want, counted from the start of the segment.
fn seek_head<R: Read + Seek>(
    input: &mut Input<'_, R>,
    head: Element,
    index: &mut Vec<u64>,
) -> Result<()> {
    elements(input, head, &mut |input, item| {
        if item.id != 0x4dbb {
            return Ok(());
        }
        let (mut wanted, mut position) = (false, None);
        elements(input, item, &mut |input, item| {
            match item.id {
                0x53ab => {
                    wanted = matches!(small(input, item)?, INFO | TRACKS | TAGS);
                }
                0x53ac => position = Some(whole(input, item)?),
                _ => {}
            }
            Ok(())
        })?;
        // A real file has each of the three once.
        if let Some(position) = position.filter(|_| wanted && index.len() < 16) {
            index.push(position);
        }
        Ok(())
    })
}

fn general<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Element,
    info: &mut MediaInfo,
) -> Result<()> {
    let (mut scale, mut length) = (1_000_000, None);
    elements(input, item, &mut |input, item| {
        match item.id {
            0x2a_d7b1 => scale = whole(input, item)?,
            0x4489 => length = Some(decimal(input, item)?),
            0x7ba9 => info.tag(Tag::Title, &string(input, item)?, input.limits()),
            _ => {}
        }
        Ok(())
    })?;
    info.duration = length
        .and_then(|length| Duration::try_from_secs_f64(length * scale as f64 / 1e9).ok())
        .and_then(|length| duration(u64::try_from(length.as_nanos()).ok()?, 1_000_000_000));
    Ok(())
}

fn track<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Element,
    info: &mut MediaInfo,
) -> Result<()> {
    let (mut kind, mut codec) = (0, None);
    let (mut width, mut height) = (0, 0);
    // What the format says to assume if they are missing.
    let (mut channels, mut rate) = (1, 8000);
    elements(input, item, &mut |input, item| {
        match item.id {
            0x83 => kind = whole(input, item)?,
            0x86 => codec = codec_of(&string(input, item)?),
            0xe0 => elements(input, item, &mut |input, item| {
                match item.id {
                    0xb0 => width = small(input, item)?,
                    0xba => height = small(input, item)?,
                    _ => {}
                }
                Ok(())
            })?,
            0xe1 => elements(input, item, &mut |input, item| {
                match item.id {
                    0x9f => channels = small(input, item)?,
                    0xb5 => rate = decimal(input, item)? as u32,
                    _ => {}
                }
                Ok(())
            })?,
            _ => {}
        }
        Ok(())
    })?;
    match kind {
        1 => info.add_video(codec, width, height, input.limits()),
        2 => info.add_audio(codec, channels, rate, input.limits()),
        _ => {}
    }
    Ok(())
}

fn codec_of(id: &str) -> Codec {
    Some(match id {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "H.265",
        "V_AV1" => "AV1",
        "V_VP8" => "VP8",
        "V_VP9" => "VP9",
        "V_THEORA" => "Theora",
        "V_MPEG1" => "MPEG-1",
        "V_MPEG2" => "MPEG-2",
        "V_MJPEG" => "Motion JPEG",
        "V_PRORES" => "ProRes",
        "A_MPEG/L3" => "MP3",
        "A_MPEG/L2" => "MP2",
        "A_OPUS" => "Opus",
        "A_VORBIS" => "Vorbis",
        "A_FLAC" => "FLAC",
        "A_ALAC" => "ALAC",
        "A_TRUEHD" => "TrueHD",
        _ if id.starts_with("V_MPEG4/ISO/") => "MPEG-4 Part 2",
        _ if id.starts_with("A_AAC") => "AAC",
        _ if id.starts_with("A_EAC3") => "E-AC-3",
        _ if id.starts_with("A_AC3") => "AC-3",
        _ if id.starts_with("A_DTS") => "DTS",
        _ if id.starts_with("A_PCM/") => "PCM",
        _ => return None,
    })
}

/// One group of tags. Those for a single chapter or track are left out.
fn tag<R: Read + Seek>(
    input: &mut Input<'_, R>,
    item: Element,
    info: &mut MediaInfo,
) -> Result<()> {
    let mut whole_file = true;
    let mut level = 50;
    elements(input, item, &mut |input, item| {
        if item.id == 0x63c0 {
            elements(input, item, &mut |input, item| {
                match item.id {
                    0x68ca => level = whole(input, item)?,
                    0x63c4..=0x63c6 | 0x63c9 if whole(input, item)? != 0 => whole_file = false,
                    _ => {}
                }
                Ok(())
            })?;
        }
        if item.id != 0x67c8 || !whole_file {
            return Ok(());
        }
        let (mut name, mut value) = (String::new(), String::new());
        elements(input, item, &mut |input, item| {
            match item.id {
                0x45a3 => name = string(input, item)?,
                0x4487 => value = string(input, item)?,
                _ => {}
            }
            Ok(())
        })?;
        let tag = match name.to_ascii_uppercase().as_str() {
            // At level 50 it can be the title of the album.
            "TITLE" if level < 50 => Tag::Title,
            "ARTIST" => Tag::Artist,
            "ALBUM" => Tag::Album,
            "ALBUM_ARTIST" => Tag::AlbumArtist,
            "DATE_RELEASED" | "DATE" => Tag::Date,
            "GENRE" => Tag::Genre,
            "TRACK" | "PART_NUMBER" => Tag::Track,
            _ => return Ok(()),
        };
        info.tag(tag, &value, input.limits());
        Ok(())
    })
}
