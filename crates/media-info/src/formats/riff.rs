//! WAV and AVI: chunks with a four-letter name and a size.

use super::{video_codec, wave_codec};
use crate::input::{Input, MAX_PIECE, Result};
use crate::types::{Tag, duration};
use crate::{MediaInfo, Reason, text};
use std::io::{Read, Seek};

#[derive(Clone, Copy)]
struct Chunk {
    name: [u8; 4],
    start: u64,
    end: u64,
    /// The size it gives, which can be more than there is.
    size: u32,
    cut: bool,
}

fn chunks<R: Read + Seek>(
    input: &mut Input<'_, R>,
    (mut at, limit): (u64, u64),
    each: &mut dyn FnMut(&mut Input<'_, R>, Chunk) -> Result<bool>,
) -> Result<()> {
    while limit.saturating_sub(at) >= 8 {
        let (name, size) = (input.bytes(at)?, input.le32(at + 4)?);
        let (start, end) = (at + 8, at + 8 + u64::from(size));
        let chunk = Chunk {
            name,
            start,
            end: end.min(limit),
            size,
            cut: end > limit,
        };
        if !each(input, chunk)? {
            return Ok(());
        }
        if chunk.cut {
            return Err(Reason::Damaged);
        }
        // Every chunk starts at an even place.
        at = end + end % 2;
    }
    Ok(())
}

struct Wave {
    codec: u32,
    channels: u32,
    rate: u32,
    bytes_per_second: u32,
}

fn wave<R: Read + Seek>(input: &mut Input<'_, R>, chunk: Chunk) -> Result<Wave> {
    let at = chunk.start;
    let mut codec = input.le16(at)?;
    if codec == 0xfffe && chunk.size >= 26 {
        codec = input.le16(at + 24)?;
    }
    Ok(Wave {
        codec,
        channels: input.le16(at + 2)?,
        rate: input.le32(at + 4)?,
        bytes_per_second: input.le32(at + 8)?,
    })
}

pub fn wav<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let mut format = None;
    let mut samples = None;
    let mut long_size = None;
    let mut data = None;
    let mut unfinished = false;
    let end = input.size;
    let mut result = chunks(input, (12, end), &mut |input, chunk| {
        match &chunk.name {
            b"fmt " => {
                let found = wave(input, chunk)?;
                let codec = wave_codec(found.codec);
                info.add_audio(codec, found.channels, found.rate, input.limits());
                format = Some(found);
            }
            b"fact" => samples = Some(input.le32(chunk.start)?),
            // For files over 4 GB.
            b"ds64" => long_size = Some(input.le64(chunk.start + 8)?),
            b"data" => {
                let there = end - chunk.start;
                match (chunk.size, long_size) {
                    (u32::MAX, Some(size)) => {
                        data = Some(size.min(there));
                        unfinished = size > there;
                    }
                    // A program that wrote without being able to go back leaves one of these.
                    (0 | u32::MAX, _) => data = Some(there),
                    (size, _) => {
                        data = Some(u64::from(size).min(there));
                        unfinished = chunk.cut;
                    }
                }
                return Ok(!unfinished && !matches!(chunk.size, 0 | u32::MAX));
            }
            b"LIST" => tags(input, chunk, info)?,
            _ => {}
        }
        Ok(true)
    });
    if let (Some(format), Some(data)) = (&format, data) {
        let plain = matches!(format.codec, 1 | 3 | 6 | 7);
        let exact = samples.filter(|&count| !plain && !unfinished && count > 0);
        info.duration = match exact {
            Some(count) => duration(u64::from(count), u64::from(format.rate)),
            None => duration(data, u64::from(format.bytes_per_second)),
        };
        info.duration_estimated = info.duration.is_some() && !plain && exact.is_none();
    }
    if unfinished || format.is_none() || data.is_none() {
        result = result.and(Err(Reason::Damaged));
    }
    result
}

fn tags<R: Read + Seek>(input: &mut Input<'_, R>, list: Chunk, info: &mut MediaInfo) -> Result<()> {
    if list.size < 4 || &input.bytes::<4>(list.start)? != b"INFO" {
        return Ok(());
    }
    chunks(input, (list.start + 4, list.end), &mut |input, chunk| {
        let tag = match &chunk.name {
            b"INAM" => Tag::Title,
            b"IART" => Tag::Artist,
            b"IPRD" => Tag::Album,
            b"ICRD" => Tag::Date,
            b"IGNR" => Tag::Genre,
            b"ITRK" | b"IPRT" => Tag::Track,
            _ => return Ok(true),
        };
        let bytes = input.piece(chunk.start, chunk.end - chunk.start, MAX_PIECE)?;
        info.tag(tag, &text::unmarked(&bytes), input.limits());
        Ok(true)
    })
}

pub fn avi<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let mut found = false;
    let end = input.size;
    chunks(input, (12, end), &mut |input, chunk| {
        if &chunk.name == b"LIST" && chunk.size >= 4 {
            match &input.bytes::<4>(chunk.start)? {
                b"hdrl" => {
                    found = true;
                    avi_header(input, chunk, info)?;
                }
                b"INFO" => tags(input, chunk, info)?,
                // More than one gigabyte: the rest repeats what the first part said.
                b"RIFF" => return Ok(false),
                _ => {}
            }
        }
        Ok(&chunk.name != b"RIFF")
    })?;
    if found { Ok(()) } else { Err(Reason::Damaged) }
}

fn avi_header<R: Read + Seek>(
    input: &mut Input<'_, R>,
    header: Chunk,
    info: &mut MediaInfo,
) -> Result<()> {
    let (mut frame_time, mut frames) = (0, 0);
    let mut longest = None;
    chunks(
        input,
        (header.start + 4, header.end),
        &mut |input, chunk| {
            match &chunk.name {
                b"avih" => {
                    (frame_time, frames) =
                        (input.le32(chunk.start)?, input.le32(chunk.start + 16)?);
                }
                b"LIST" if chunk.size >= 4 => match &input.bytes::<4>(chunk.start)? {
                    b"strl" => longest = longest.max(stream(input, chunk, info)?),
                    // The first header counts only the frames of the first gigabyte.
                    b"odml" => chunks(input, (chunk.start + 4, chunk.end), &mut |input, chunk| {
                        if &chunk.name == b"dmlh" {
                            frames = input.le32(chunk.start)?;
                        }
                        Ok(true)
                    })?,
                    _ => {}
                },
                _ => {}
            }
            Ok(true)
        },
    )?;
    let from_frames = duration(u64::from(frames) * u64::from(frame_time), 1_000_000);
    info.duration = longest.or(from_frames);
    Ok(())
}

fn stream<R: Read + Seek>(
    input: &mut Input<'_, R>,
    list: Chunk,
    info: &mut MediaInfo,
) -> Result<Option<std::time::Duration>> {
    let mut kind = *b"    ";
    let mut handler = *b"    ";
    let mut length = None;
    chunks(input, (list.start + 4, list.end), &mut |input, chunk| {
        let at = chunk.start;
        match (&chunk.name, &kind) {
            (b"strh", _) => {
                (kind, handler) = (input.bytes(at)?, input.bytes(at + 4)?);
                let (scale, rate) = (input.le32(at + 20)?, input.le32(at + 24)?);
                let count = u64::from(input.le32(at + 32)?);
                length = duration(count.saturating_mul(u64::from(scale)), u64::from(rate));
            }
            (b"strf", b"vids") => {
                let (width, height) = (input.le32(at + 4)?, input.le32(at + 8)?);
                let four = input.bytes(at + 16)?;
                let codec = video_codec(four).or_else(|| video_codec(handler));
                // A negative height means that the picture is stored from top to bottom.
                let height = height.cast_signed().unsigned_abs();
                info.add_video(codec, width, height, input.limits());
            }
            (b"strf", b"auds") => {
                let found = wave(input, chunk)?;
                let codec = wave_codec(found.codec);
                info.add_audio(codec, found.channels, found.rate, input.limits());
            }
            _ => {}
        }
        Ok(true)
    })?;
    Ok(length.filter(|_| matches!(&kind, b"vids" | b"auds")))
}
