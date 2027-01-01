//! Gets the sound out of a recording or a video, as one channel. The file is hostile until proven otherwise, so
//! this runs only in the locked-down host. The format is recognised by the content, never by a name.

use crate::LONGEST_RECORDING_SECONDS;
use ropus::{Channels, DecodeMode};
use std::panic::{AssertUnwindSafe, catch_unwind};
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder};
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::packet::Packet;
use symphonia::core::units::Timestamp;

/// Seconds of sound handed over at once.
const BLOCK_SECONDS: usize = 10;
/// Opus is made for a few rates, and this is the one that the models listen to.
const OPUS_RATE: u32 = 16_000;
/// 120 ms, the longest packet of Opus.
const OPUS_PACKET: usize = OPUS_RATE as usize * 120 / 1000;
/// After so many broken packets in a row there is nothing more to expect.
const BROKEN: usize = 1_000;

/// One stretch of sound.
pub struct Block<'a> {
    pub rate: u32,
    pub samples: &'a [f32],
    /// What the file claims.
    pub total_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Complete,
    /// Some of it could not be read, was too long, or `sink` had enough.
    Partial,
    /// There is no sound in it, or none that can be read.
    NoSound,
}

enum Decoder {
    Usual(Box<dyn AudioDecoder>),
    Opus(Box<ropus::Decoder>, Vec<f32>),
}

impl Decoder {
    fn new(codec: &AudioCodecParameters) -> Option<Self> {
        if codec.codec != CODEC_ID_OPUS {
            let codecs = symphonia::default::get_codecs();
            let made = codecs.make_audio_decoder(codec, &Default::default());
            return made.ok().map(Self::Usual);
        }
        // Surround sound is packed in another way.
        let channels = codec
            .channels
            .as_ref()
            .map_or(1, |channels| channels.count());
        let decoder =
            (channels <= 2).then(|| ropus::Decoder::new(OPUS_RATE, Channels::Mono).ok())??;
        Some(Self::Opus(Box::new(decoder), vec![0.0; OPUS_PACKET]))
    }

    /// Adds the sound of one packet to `out`, as one channel. Returns its rate, or `None` if it is broken.
    fn decode(
        &mut self,
        packet: &Packet,
        scratch: &mut Vec<f32>,
        out: &mut Vec<f32>,
    ) -> Option<u32> {
        match self {
            Self::Opus(decoder, samples) => {
                let count = decoder
                    .decode_float(&packet.data, samples, DecodeMode::Normal)
                    .ok()?;
                out.extend_from_slice(samples.get(..count)?);
                Some(OPUS_RATE)
            }
            Self::Usual(decoder) => {
                let sound = decoder.decode(packet).ok()?;
                let channels = sound.spec().channels().count().max(1);
                let rate = sound.spec().rate();
                scratch.clear();
                sound.copy_to_vec_interleaved(scratch);
                let mix = |frame: &[f32]| frame.iter().sum::<f32>() / channels as f32;
                out.extend(scratch.chunks_exact(channels).map(mix));
                Some(rate)
            }
        }
    }
}

/// Plays the first sound track to `sink`, which returns false when it has enough.
pub fn play(source: Box<dyn MediaSource>, sink: &mut dyn FnMut(Block<'_>) -> bool) -> End {
    // A mistake in a decoder must cost one file, not the process. What was heard so far stays.
    let mut heard = false;
    let mut sink = |block: Block<'_>| {
        heard = true;
        sink(block)
    };
    let end = catch_unwind(AssertUnwindSafe(|| run(source, &mut sink)));
    match end {
        Ok(end) if heard || end == End::NoSound => end,
        Err(_) if heard => End::Partial,
        _ => End::NoSound,
    }
}

fn run(source: Box<dyn MediaSource>, sink: &mut dyn FnMut(Block<'_>) -> bool) -> End {
    let stream = MediaSourceStream::new(source, Default::default());
    let probe = symphonia::default::get_probe();
    let opened = probe.probe(&Hint::new(), stream, Default::default(), Default::default());
    let Ok(mut format) = opened else {
        return End::NoSound;
    };
    let Some(track) = format.default_track(TrackType::Audio) else {
        return End::NoSound;
    };
    let Some(mut decoder) = track
        .codec_params
        .as_ref()
        .and_then(|codec| codec.audio())
        .and_then(Decoder::new)
    else {
        return End::NoSound;
    };
    let (id, base, start) = (track.id, track.time_base, track.start_ts);
    let ms = |at: Timestamp| {
        let time = base?.calc_time(at)?.as_millis();
        u64::try_from(time).ok()
    };
    let total_ms = track
        .duration
        .zip(base)
        .and_then(|(long, base)| base.calc_duration(long))
        .and_then(|time| u64::try_from(time.as_millis()).ok())
        .filter(|&total| total > 0);

    let mut samples: Vec<f32> = Vec::new();
    let mut scratch = Vec::new();
    // Milliseconds handed over in full blocks.
    let mut given_ms = 0;
    let mut rate = 0;
    let mut broken = 0;
    let mut complete = true;
    let mut give = |samples: &mut Vec<f32>, rate: u32, given_ms: &mut u64| {
        if samples.is_empty() || rate == 0 {
            return true;
        }
        let go_on = sink(Block {
            rate,
            samples,
            total_ms,
        });
        *given_ms += samples.len() as u64 * 1000 / u64::from(rate);
        samples.clear();
        go_on
    };
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::ResetRequired) => {
                // Another recording begins in the same file.
                complete = false;
                break;
            }
            Err(_) => {
                complete = false;
                break;
            }
        };
        if packet.track_id != id {
            continue;
        }
        let before = samples.len();
        let Some(now) = decoder.decode(&packet, &mut scratch, &mut samples) else {
            samples.truncate(before);
            broken += 1;
            complete = false;
            if broken > BROKEN {
                break;
            }
            continue;
        };
        broken = 0;
        if now != rate {
            // What came before has the old rate.
            let new = samples.split_off(before);
            if !give(&mut samples, rate, &mut given_ms) {
                return End::Partial;
            }
            samples = new;
            rate = now;
        }
        // Where sound is missing, times would be too early from there on.
        let new = samples.len() - before;
        let here = given_ms + before as u64 * 1000 / u64::from(rate.max(1));
        let wanted = ms(packet.pts).map(|at| at.saturating_sub(ms(start).unwrap_or(0)));
        if let Some(gap) = wanted.and_then(|wanted| wanted.checked_sub(here))
            && (500..LONGEST_RECORDING_SECONDS * 1000).contains(&gap)
        {
            let silence = (gap * u64::from(rate) / 1000) as usize;
            // Long silence goes out in blocks too, so that a false time cannot fill the memory.
            let sound = samples.split_off(samples.len() - new);
            let mut left = silence;
            while left > 0 {
                let step = left.min(rate as usize * BLOCK_SECONDS);
                samples.resize(samples.len() + step, 0.0);
                left -= step;
                if !give(&mut samples, rate, &mut given_ms) {
                    return End::Partial;
                }
            }
            samples = sound;
        }
        if samples.len() >= rate as usize * BLOCK_SECONDS
            && !give(&mut samples, rate, &mut given_ms)
        {
            return End::Partial;
        }
        if given_ms > LONGEST_RECORDING_SECONDS * 1000 {
            return End::Partial;
        }
    }
    let go_on = give(&mut samples, rate, &mut given_ms);
    // A file that was cut off can end without any error.
    let short = total_ms.is_some_and(|total| given_ms + 1000 < total - total / 50);
    if complete && go_on && !short {
        End::Complete
    } else {
        End::Partial
    }
}
