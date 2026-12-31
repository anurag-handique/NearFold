//! MP3: frames without a header for the whole file.

use super::id3;
use crate::input::{Input, Result};
use crate::types::duration;
use crate::{Format, MediaInfo, Reason};
use std::io::{Read, Seek};

/// How far after the tags the first frame may be.
const MAX_GAP: u64 = 64 << 10;

pub fn recognise<R: Read + Seek>(input: &mut Input<'_, R>) -> Result<Format> {
    let tagged = match id3::find(input, 0) {
        // Cut off inside the tags. Other formats that start this way are rare.
        Err(Reason::Damaged) => return Ok(Format::Mp3),
        found => found?,
    };
    let start = tagged.map_or(0, |tag| tag.end);
    if input.size.saturating_sub(start) >= 4 && &input.bytes::<4>(start)? == b"fLaC" {
        return Ok(Format::Flac);
    }
    first_frame(input, start)?
        .map(|_| Format::Mp3)
        .ok_or(Reason::Unsupported)
}

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    let start = id3::read(input, 0, info)?.unwrap_or(0);
    let old_tag = id3::read_old(input, info)?;
    let (at, frame) = first_frame(input, start)?.ok_or(Reason::Damaged)?;
    info.add_audio(Some("MP3"), frame.channels, frame.rate, input.limits());

    // The first frame often holds no sound but the number of frames.
    let side = match (frame.newest, frame.channels) {
        (true, 1) => 17,
        (true, _) => 32,
        (false, 1) => 9,
        (false, _) => 17,
    };
    let counted = |input: &mut Input<'_, R>| {
        let place = at + 4 + side;
        if place + 12 <= at + frame.size
            && matches!(&input.bytes::<4>(place)?, b"Xing" | b"Info")
            && input.be32(place + 4)? & 1 != 0
        {
            return input.be32(place + 8).map(Some);
        }
        if frame.size >= 54 && &input.bytes::<4>(at + 36)? == b"VBRI" {
            return input.be32(at + 50).map(Some);
        }
        Ok(None)
    };
    if let Some(frames) = counted(input)? {
        let samples = u64::from(frames) * frame.samples;
        info.duration = duration(samples, u64::from(frame.rate));
    }
    if info.duration.is_none() {
        // Right if all frames have the same size, which nothing in the file says.
        let end = input.size - if old_tag { 128 } else { 0 };
        let bits = end.saturating_sub(at) * 8;
        info.duration = duration(bits, u64::from(frame.bits_per_second));
        info.duration_estimated = info.duration.is_some();
    }
    Ok(())
}

struct Frame {
    /// MPEG-1, and not one of the versions for lower rates.
    newest: bool,
    channels: u32,
    rate: u32,
    bits_per_second: u32,
    samples: u64,
    size: u64,
}

fn frame(header: [u8; 4]) -> Option<Frame> {
    let [0xff, second, third, fourth] = header else {
        return None;
    };
    // Eleven bits set, then the version, and layer 3.
    let shift = match second >> 3 {
        0b11111 => 0,
        0b11110 => 1,
        0b11100 => 2,
        _ => return None,
    };
    if second >> 1 & 3 != 1 {
        return None;
    }
    let newest = shift == 0;
    let rates = match newest {
        true => [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
        false => [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    };
    let bits_per_second = 1000
        * *rates
            .get(usize::from(third >> 4))
            .filter(|&&rate| rate > 0)?;
    let rate = [44_100, 48_000, 32_000].get(usize::from(third >> 2 & 3))? >> shift;
    let samples = if newest { 1152 } else { 576 };
    let padding = u64::from(third >> 1 & 1);
    Some(Frame {
        newest,
        channels: if fourth >> 6 == 3 { 1 } else { 2 },
        rate,
        bits_per_second,
        samples,
        size: samples / 8 * u64::from(bits_per_second) / u64::from(rate) + padding,
    })
}

/// Three frames in a row, or up to the end of a very short file. One alone can be chance.
fn first_frame<R: Read + Seek>(
    input: &mut Input<'_, R>,
    start: u64,
) -> Result<Option<(u64, Frame)>> {
    // Without tags in front, the file must start with a frame: many other files hold bytes that look
    // like one somewhere.
    let gap = if start == 0 { 1 } else { MAX_GAP };
    'places: for at in start..(start + gap).min(input.size.saturating_sub(3)) {
        if input.bytes::<1>(at)? != [0xff] {
            continue;
        }
        let Some(first) = frame(input.bytes(at)?) else {
            continue;
        };
        let mut next = at + first.size;
        for number in 1..3 {
            if next + 4 > input.size {
                if number == 1 {
                    continue 'places;
                }
                break;
            }
            match frame(input.bytes(next)?) {
                Some(frame) if frame.rate == first.rate => next += frame.size,
                _ => continue 'places,
            }
        }
        return Ok(Some((at, first)));
    }
    Ok(None)
}
