//! The microphone that the person chose, or the one that the system uses. It is open only between [`Recording::start`] and the end of
//! the recording. The sound is kept in memory and in no other place.

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// To open the microphone. Some take a moment, such as wireless ones.
const OPENING: Duration = Duration::from_secs(8);

/// Why there is no sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// There is none, or it was unplugged.
    Missing,
    /// The system does not let apps listen.
    NotAllowed,
    /// Another program holds it, or it does not work.
    NotWorking,
}

/// One channel.
#[derive(Default)]
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<i16>,
}

pub struct Recording {
    stop: Sender<()>,
    sound: Receiver<Sound>,
    rate: u32,
    kept: Arc<Mutex<Vec<i16>>>,
}

impl Recording {
    /// Listens until [`finish`](Self::finish), for at most this many seconds, or until it is dropped.
    pub fn start(longest_seconds: usize, name: &str) -> Result<Self, Problem> {
        let (stop, stopped) = channel::<()>();
        let (give_start, start) = channel();
        let (give_sound, sound) = channel();
        // A stream must stay on the thread that made it.
        let kept = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&kept);
        let name = name.to_owned();
        thread::spawn(move || match open(&kept, longest_seconds, &name) {
            Ok((stream, rate)) => {
                if give_start.send(Ok(rate)).is_err() {
                    return;
                }
                let _ = stopped.recv_timeout(Duration::from_secs(longest_seconds as u64));
                drop(stream);
                let samples = std::mem::take(&mut *held(&kept));
                let _ = give_sound.send(Sound { rate, samples });
            }
            Err(problem) => {
                let _ = give_start.send(Err(problem));
            }
        });
        match start.recv_timeout(OPENING) {
            Ok(started) => started.map(|rate| Self {
                stop,
                sound,
                rate,
                kept: heard,
            }),
            Err(_) => Err(Problem::NotWorking),
        }
    }

    /// A copy of what was said up to now. The microphone stays open.
    pub fn so_far(&self) -> Sound {
        Sound {
            rate: self.rate,
            samples: held(&self.kept).clone(),
        }
    }

    /// How loud the last tenth of a second was, from 0 to 100, to draw it.
    pub fn level(&self) -> u8 {
        let kept = held(&self.kept);
        let last = &kept[kept.len().saturating_sub(self.rate as usize / 10)..];
        loudness(last)
    }

    /// Closes the microphone.
    pub fn finish(self) -> Sound {
        let _ = self.stop.send(());
        self.sound
            .recv_timeout(OPENING)
            .unwrap_or_else(|_| Sound::default())
    }
}

/// The loudest sample. Ordinary speech stays far below the most a microphone takes, so it is drawn larger.
fn loudness(samples: &[i16]) -> u8 {
    let peak = samples
        .iter()
        .map(|one| one.unsigned_abs())
        .max()
        .unwrap_or(0);
    (u32::from(peak) * 300 / u32::from(i16::MAX.unsigned_abs())).min(100) as u8
}

/// Whether nobody spoke after this sample. Compared with the speech before it, because every room has its own noise.
pub fn is_quiet_after(samples: &[i16], at: usize) -> bool {
    let (before, after) = samples.split_at(at.min(samples.len()));
    let (before, after) = (loudness(before), loudness(after));
    after <= (before / 6).max(2)
}

fn held(kept: &Mutex<Vec<i16>>) -> std::sync::MutexGuard<'_, Vec<i16>> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

fn why(error: &cpal::Error) -> Problem {
    match error.kind() {
        ErrorKind::PermissionDenied => Problem::NotAllowed,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Problem::Missing,
        _ => Problem::NotWorking,
    }
}

fn open(kept: &Arc<Mutex<Vec<i16>>>, seconds: usize, name: &str) -> Result<(Stream, u32), Problem> {
    let device = super::devices::microphone(&cpal::default_host(), name).ok_or(Problem::Missing)?;
    let usual = device.default_input_config().map_err(|error| why(&error))?;
    let config: StreamConfig = usual.config();
    let most = seconds * config.sample_rate as usize;
    let stream = match usual.sample_format() {
        SampleFormat::I16 => listen::<i16>(&device, config, kept, most),
        SampleFormat::I32 => listen::<i32>(&device, config, kept, most),
        SampleFormat::U8 => listen::<u8>(&device, config, kept, most),
        SampleFormat::U16 => listen::<u16>(&device, config, kept, most),
        SampleFormat::F32 => listen::<f32>(&device, config, kept, most),
        _ => return Err(Problem::NotWorking),
    }
    .map_err(|error| why(&error))?;
    stream.play().map_err(|error| why(&error))?;
    Ok((stream, config.sample_rate))
}

fn listen<T>(
    device: &cpal::Device,
    config: StreamConfig,
    kept: &Arc<Mutex<Vec<i16>>>,
    most: usize,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let kept = Arc::clone(kept);
    let channels = usize::from(config.channels.max(1));
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| mix(&mut held(&kept), data, channels, most),
        // A microphone that goes away leaves what was said before.
        |_| {},
        None,
    )
}

/// Adds the middle of all channels, up to `most` samples.
fn mix<T: Sample>(kept: &mut Vec<i16>, data: &[T], channels: usize, most: usize)
where
    f32: FromSample<T>,
{
    for frame in data.chunks_exact(channels) {
        if kept.len() >= most {
            return;
        }
        let sum: f32 = frame.iter().map(|&one| f32::from_sample(one)).sum();
        let middle = (sum / channels as f32).clamp(-1.0, 1.0);
        kept.push((middle * f32::from(i16::MAX)) as i16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_is_nothing_in_silence_and_stops_at_the_top() {
        assert_eq!(loudness(&[]), 0);
        assert_eq!(loudness(&[0, 0]), 0);
        assert_eq!(loudness(&[100, -3277]), 30);
        assert_eq!(loudness(&[i16::MIN]), 100);
    }

    #[test]
    fn silence_is_judged_by_the_speech_before_it() {
        assert!(is_quiet_after(&[9000, 100], 1));
        assert!(is_quiet_after(&[9000], 5));
        assert!(!is_quiet_after(&[9000, 8000], 1));
    }

    #[test]
    fn channels_become_one_and_nothing_is_kept_past_the_end() {
        let mut kept = Vec::new();
        mix(&mut kept, &[1.0_f32, 0.0, -1.0, -1.0, 5.0, 5.0, 0.3], 2, 10);
        assert_eq!(kept, [16383, -32767, 32767]);
        mix(&mut kept, &[0_i16; 40], 1, 10);
        assert_eq!(kept.len(), 10);
        let mut middle = Vec::new();
        mix(&mut middle, &[u16::MAX / 2 + 1], 1, 1);
        assert_eq!(middle, [0]);
        mix(&mut middle, &[f32::NAN], 1, 5);
        assert_eq!(middle, [0, 0]);
    }
}
