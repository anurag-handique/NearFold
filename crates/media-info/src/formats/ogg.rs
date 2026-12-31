//! Ogg: pages that carry pieces of one or more streams.

use super::flac;
use crate::input::{Input, Result};
use crate::types::duration;
use crate::{MediaInfo, Reason};
use std::io::{Cursor, Read, Seek};
use std::time::Duration;

/// The most that one page can take up.
const MAX_PAGE: u64 = 27 + 255 + 255 * 255;
/// The second packet has the tags, and can hold large pictures. Only its start is kept.
const MAX_PACKET: usize = 256 << 10;
/// Pages to look at for the descriptions at the start.
const MAX_PAGES: usize = 256;

struct Page {
    stream: u32,
    first: bool,
    sizes: Vec<u8>,
    content: u64,
    end: u64,
}

fn page<R: Read + Seek>(input: &mut Input<'_, R>, at: u64) -> Result<Page> {
    let header = input.bytes::<27>(at)?;
    if &header[..5] != b"OggS\0" {
        return Err(Reason::Damaged);
    }
    let count = u64::from(header[26]);
    let sizes = input.piece(at + 27, count, 255)?;
    let content = at + 27 + count;
    Ok(Page {
        stream: input.le32(at + 14)?,
        first: header[5] & 2 != 0,
        end: content + sizes.iter().map(|&size| u64::from(size)).sum::<u64>(),
        sizes,
        content,
    })
}

struct Stream {
    number: u32,
    /// Samples per second, and samples at the start that are not played. 0 for video.
    rate: u32,
    skipped: u64,
    /// What stands before the tags in the second packet. `None` once they were read, or if there are
    /// none.
    tags: Option<&'static [u8]>,
    packet: Vec<u8>,
}

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let mut streams: Vec<Stream> = Vec::new();
    let mut at = 0;
    for _ in 0..MAX_PAGES {
        if at >= input.size {
            break;
        }
        let page = page(input, at)?;
        if page.end > input.size {
            return Err(Reason::Damaged);
        }
        at = page.end;
        if page.first {
            if streams.len() < input.limits().tracks {
                streams.extend(describe(input, &page, info)?);
            }
            continue;
        }
        let stream = streams
            .iter_mut()
            .find(|stream| stream.number == page.stream);
        if let Some(stream) = stream {
            collect(input, &page, stream, info)?;
        }
        if streams.iter().all(|stream| stream.tags.is_none()) {
            break;
        }
    }
    let mut longest = None;
    for stream in &streams {
        longest = longest.max(length(input, stream)?);
    }
    // Ogg FLAC says it at the start too, which counts if the end is missing.
    info.duration = longest.or(info.duration);
    Ok(())
}

/// The first page of a stream says what it is.
fn describe<R: Read + Seek>(
    input: &mut Input<'_, R>,
    page: &Page,
    info: &mut MediaInfo,
) -> Result<Option<Stream>> {
    let mut start = input.piece(page.content, page.end - page.content, 64)?;
    start.resize(64, 0);
    let limits = input.limits();
    let number =
        |at: usize| u32::from_le_bytes([start[at], start[at + 1], start[at + 2], start[at + 3]]);
    let big = |at: usize| u32::from_be_bytes([0, start[at], start[at + 1], start[at + 2]]);
    let (rate, skipped, tags): (u32, u64, &'static [u8]) = if start.starts_with(b"\x01vorbis") {
        info.add_audio(Some("Vorbis"), u32::from(start[11]), number(12), limits);
        (number(12), 0, b"\x03vorbis")
    } else if start.starts_with(b"OpusHead") {
        // Opus always counts 48,000 samples a second. The rate given here is that of the original.
        info.add_audio(Some("Opus"), u32::from(start[9]), 48_000, limits);
        (48_000, u64::from(number(10) & 0xffff), b"OpusTags")
    } else if start.starts_with(b"\x7fFLAC") && &start[9..13] == b"fLaC" {
        let bytes: [u8; 34] = start[17..51].try_into().expect("34 bytes");
        flac::stream_info(info, bytes, limits);
        let rate = info.audio.last().and_then(|audio| audio.sample_rate);
        (rate.unwrap_or(0), 0, b"\x04")
    } else if start.starts_with(b"\x80theora") {
        info.add_video(Some("Theora"), big(14), big(17), limits);
        (0, 0, b"\x81theora")
    } else if start.starts_with(b"Speex   ") {
        info.add_audio(Some("Speex"), number(48), number(36), limits);
        (number(36), 0, b"")
    } else {
        return Ok(None);
    };
    Ok(Some(Stream {
        number: page.stream,
        rate,
        skipped,
        tags: Some(tags),
        packet: Vec::new(),
    }))
}

/// Puts the second packet of a stream together, and reads it when it is complete or long enough.
fn collect<R: Read + Seek>(
    input: &mut Input<'_, R>,
    page: &Page,
    stream: &mut Stream,
    info: &mut MediaInfo,
) -> Result<()> {
    let Some(mark) = stream.tags else {
        return Ok(());
    };
    // A piece of fewer than 255 bytes is the last one of a packet.
    let last = page.sizes.iter().position(|&size| size < 255);
    let pieces = &page.sizes[..last.map_or(page.sizes.len(), |last| last + 1)];
    let size = pieces.iter().map(|&size| u64::from(size)).sum();
    let bytes = input.piece(page.content, size, usize::MAX)?;
    stream.packet.extend(bytes);
    if last.is_none() && stream.packet.len() < MAX_PACKET {
        return Ok(());
    }
    stream.tags = None;
    let packet = std::mem::take(&mut stream.packet);
    // FLAC puts a type and a size of four bytes before them.
    let start = if mark == b"\x04" {
        4
    } else {
        mark.len() as u64
    };
    // FLAC may have other descriptions first, and marks its last one with the highest bit.
    let marked = match mark {
        b"\x04" => packet.first().is_some_and(|&kind| kind & 0x7f == 4),
        _ => packet.starts_with(mark),
    };
    if marked {
        let end = packet.len() as u64;
        let mut inside = Input::new(Cursor::new(packet), input.guard)?;
        match flac::comments(&mut inside, start, end, info) {
            // The rest is missing here because it was not collected, not because of damage.
            Err(Reason::Damaged) if last.is_none() => {}
            result => result?,
        }
    }
    Ok(())
}

/// The last page of a stream says how many samples there were.
fn length<R: Read + Seek>(input: &mut Input<'_, R>, stream: &Stream) -> Result<Option<Duration>> {
    if stream.rate == 0 {
        return Ok(None);
    }
    let start = input.size.saturating_sub(2 * MAX_PAGE);
    let bytes = input.piece(start, input.size - start, 2 * MAX_PAGE as usize)?;
    let number = stream.number.to_le_bytes();
    let position = bytes.windows(27).rev().find_map(|header| {
        let position = u64::from_le_bytes(*header[6..].first_chunk()?);
        // All ones: no packet ends on this page.
        let ours = header.starts_with(b"OggS\0") && header[14..18] == number;
        (ours && position != u64::MAX).then_some(position)
    });
    Ok(position.and_then(|position| {
        duration(
            position.saturating_sub(stream.skipped),
            u64::from(stream.rate),
        )
    }))
}
