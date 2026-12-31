mod aiff;
mod asf;
mod flac;
mod id3;
mod matroska;
mod mp3;
mod mp4;
mod ogg;
mod riff;

use crate::input::{Input, Result};
use crate::{Codec, Format, MediaInfo, Reason};
use std::io::{Read, Seek};

pub fn recognise<R: Read + Seek>(input: &mut Input<'_, R>) -> Result<Format> {
    let mut start = input.piece(0, input.size, 16)?;
    start.resize(16, 0);
    let four = |at: usize| &start[at..at + 4];
    Ok(match four(0) {
        b"RIFF" | b"RF64" | b"BW64" => match four(8) {
            b"WAVE" => Format::Wav,
            b"AVI " => Format::Avi,
            _ => return Err(Reason::Unsupported),
        },
        b"FORM" if matches!(four(8), b"AIFF" | b"AIFC") => Format::Aiff,
        b"fLaC" => Format::Flac,
        b"OggS" => Format::Ogg,
        [0x1a, 0x45, 0xdf, 0xa3] => matroska::recognise(input)?,
        _ if start == asf::HEADER => Format::WindowsMedia,
        _ => match mp4::recognise(input)? {
            Some(format) => format,
            // Last, because it has no clear mark and a few bytes can look like it.
            None => mp3::recognise(input)?,
        },
    })
}

pub fn read<R: Read + Seek>(input: &mut Input<'_, R>, info: &mut MediaInfo) -> Result<()> {
    match info.format {
        Format::Mp4 | Format::QuickTime => mp4::read(input, info),
        Format::Matroska | Format::WebM => matroska::read(input, info),
        Format::Avi => riff::avi(input, info),
        Format::Wav => riff::wav(input, info),
        Format::WindowsMedia => asf::read(input, info),
        Format::Mp3 => mp3::read(input, info),
        Format::Flac => flac::read(input, info),
        Format::Ogg => ogg::read(input, info),
        Format::Aiff => aiff::read(input, info),
    }
}

/// The four letters that MP4, QuickTime, AVI and Windows Media use for pictures.
fn video_codec(four: [u8; 4]) -> Codec {
    Some(match &four.map(|letter| letter.to_ascii_uppercase()) {
        b"AVC1" | b"AVC3" | b"H264" | b"X264" => "H.264",
        b"HVC1" | b"HEV1" | b"HEVC" | b"H265" | b"X265" => "H.265",
        b"AV01" => "AV1",
        b"VP08" | b"VP80" => "VP8",
        b"VP09" | b"VP90" => "VP9",
        b"MP4V" | b"FMP4" | b"XVID" | b"DIVX" | b"DX50" => "MPEG-4 Part 2",
        b"MJPG" | b"JPEG" => "Motion JPEG",
        b"S263" | b"H263" => "H.263",
        b"APCH" | b"APCN" | b"APCS" | b"APCO" | b"AP4H" | b"AP4X" => "ProRes",
        b"WMV1" => "Windows Media Video 7",
        b"WMV2" => "Windows Media Video 8",
        b"WMV3" => "Windows Media Video 9",
        b"WVC1" => "VC-1",
        _ => return None,
    })
}

/// The number that WAV, AVI and Windows Media use for sound.
fn wave_codec(number: u32) -> Codec {
    Some(match number {
        1 | 3 => "PCM",
        2 | 0x11 => "ADPCM",
        6 => "A-law",
        7 => "µ-law",
        0x50 => "MP2",
        0x55 => "MP3",
        0xff | 0x1610 => "AAC",
        0x160 | 0x161 => "Windows Media Audio",
        0x162 => "Windows Media Audio Professional",
        0x163 => "Windows Media Audio Lossless",
        0x2000 => "AC-3",
        0xf1ac => "FLAC",
        _ => return None,
    })
}
