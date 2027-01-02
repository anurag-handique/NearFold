//! Reads text aloud with a voice that the person has downloaded. A separate, locked-down process makes the sound,
//! sentence by sentence, and the chosen speaker plays it. Neither text nor sound is kept.

use super::{Inner, lock, speaker};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use neofile_speech::words::{is_devanagari, is_hindi};
use neofile_speech::{Failure, Model, VOICES};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// To open the speaker. Some take a moment, such as wireless ones.
const OPENING: Duration = Duration::from_secs(8);
/// The speaker still has this much to play when nothing is left here.
const LAST: Duration = Duration::from_millis(300);

/// The voice for this text, if it was downloaded. One Hindi word is enough for the Hindi one, which also knows
/// Latin letters. The English one would leave it out.
fn voice_for(text: &str, is_here: impl Fn(&Model) -> bool) -> Option<&'static Model> {
    let find = |language| {
        VOICES
            .iter()
            .find(|voice| voice.language == language && is_here(voice))
    };
    if text.contains(is_devanagari)
        && let Some(hindi) = find("hi")
    {
        return Some(hindi);
    }
    if is_hindi(text) { None } else { find("en") }
}

/// Starts to read in the background, in place of what is read now. Without a downloaded voice, or if it does not
/// work, a voice of the system reads.
pub fn say(inner: &Arc<Inner>, text: &str) {
    let cancel = be_quiet(inner);
    let Some(voice) = voice_for(text, |voice| inner.is_here(voice)) else {
        inner.speaker.say(text);
        return;
    };
    let inner = Arc::clone(inner);
    let text = speaker::cut(text).to_owned();
    thread::spawn(move || {
        let Some(output) = Output::open(lock(&inner.output).clone()) else {
            return;
        };
        let mut is_heard = false;
        let result = inner.talk(voice, |talker| {
            talker.say(&text, output.rate, &cancel, &mut |sound| {
                is_heard = true;
                lock(&output.sound).extend(sound);
            })
        });
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if result.is_err_and(|failure| failure != Failure::Cancelled) && !is_heard {
            inner.speaker.say(&text);
            return;
        }
        while !cancel.load(Ordering::Relaxed) && !lock(&output.sound).is_empty() {
            thread::sleep(Duration::from_millis(30));
        }
        if !cancel.load(Ordering::Relaxed) {
            thread::sleep(LAST);
        }
    });
}

/// Opens the voice while the person still speaks, because the answer is read aloud. A failure is told when it reads.
pub fn prepare(inner: &Arc<Inner>, language: &str) {
    let found = VOICES
        .iter()
        .find(|voice| voice.language == language && inner.is_here(voice));
    if let Some(voice) = found {
        let inner = Arc::clone(inner);
        thread::spawn(move || {
            let _ = inner.talk(voice, |talker| talker.start(&AtomicBool::new(false)));
        });
    }
}

/// Ends everything that is read now. Returns what ends the next text.
pub fn be_quiet(inner: &Inner) -> Arc<AtomicBool> {
    let next = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *lock(&inner.quiet), Arc::clone(&next)).store(true, Ordering::Relaxed);
    inner.speaker.stop();
    next
}

/// The speaker, open until this is dropped.
struct Output {
    rate: u32,
    /// What is still to be played. One channel.
    sound: Arc<Mutex<VecDeque<i16>>>,
    _close: Sender<()>,
}

impl Output {
    fn open(name: String) -> Option<Self> {
        let sound = Arc::default();
        let (close, closed) = channel();
        let (give, rate) = channel();
        let to_play = Arc::clone(&sound);
        // A stream must stay on the thread that made it.
        thread::spawn(move || play(&to_play, &name, &give, &closed));
        let rate = rate.recv_timeout(OPENING).ok()?;
        Some(Self {
            rate,
            sound,
            _close: close,
        })
    }
}

/// Gives the rate when the speaker is open.
fn play(sound: &Arc<Mutex<VecDeque<i16>>>, name: &str, give: &Sender<u32>, closed: &Receiver<()>) {
    let Some((stream, rate)) = open(sound, name) else {
        return;
    };
    if stream.play().is_ok() && give.send(rate).is_ok() {
        // Ends when the other side is dropped.
        let _ = closed.recv();
    }
}

fn open(sound: &Arc<Mutex<VecDeque<i16>>>, name: &str) -> Option<(Stream, u32)> {
    let device = super::devices::speaker(&cpal::default_host(), name)?;
    let usual = device.default_output_config().ok()?;
    let config: StreamConfig = usual.config();
    let stream = match usual.sample_format() {
        SampleFormat::I16 => stream::<i16>(&device, config, sound),
        SampleFormat::I32 => stream::<i32>(&device, config, sound),
        SampleFormat::U8 => stream::<u8>(&device, config, sound),
        SampleFormat::U16 => stream::<u16>(&device, config, sound),
        SampleFormat::F32 => stream::<f32>(&device, config, sound),
        _ => return None,
    };
    Some((stream.ok()?, config.sample_rate))
}

fn stream<T: SizedSample + FromSample<i16>>(
    device: &cpal::Device,
    config: StreamConfig,
    sound: &Arc<Mutex<VecDeque<i16>>>,
) -> Result<Stream, cpal::Error> {
    let sound = Arc::clone(sound);
    let channels = usize::from(config.channels.max(1));
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &_| fill(data, &mut lock(&sound), channels),
        |_| {},
        None,
    )
}

/// The same on all channels, and silence when nothing is there.
fn fill<T: SizedSample + FromSample<i16>>(
    data: &mut [T],
    sound: &mut VecDeque<i16>,
    channels: usize,
) {
    for frame in data.chunks_mut(channels) {
        frame.fill(T::from_sample(sound.pop_front().unwrap_or(0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_fits_the_letters_and_is_one_that_is_here() {
        let id = |text, here: &[&str]| {
            voice_for(text, |voice| here.contains(&voice.language)).map(|voice| voice.language)
        };
        assert_eq!(id("The rent is due.", &["en", "hi"]), Some("en"));
        assert_eq!(id("किराया देना है", &["en", "hi"]), Some("hi"));
        assert_eq!(id("The file किराया.pdf is new.", &["en", "hi"]), Some("hi"));
        assert_eq!(id("The file किराया.pdf is new.", &["en"]), Some("en"));
        assert_eq!(id("किराया देना है", &["en"]), None);
        assert_eq!(id("The rent is due.", &["hi"]), None);
    }

    #[test]
    fn sound_goes_to_all_channels_and_ends_in_silence() {
        let mut sound = VecDeque::from([i16::MAX, i16::MIN]);
        let mut data = [0.5_f32; 7];
        fill(&mut data, &mut sound, 2);
        assert!(data[0] > 0.99 && data[0].to_bits() == data[1].to_bits());
        assert!((data[2] + 1.0).abs() < 0.001);
        assert_eq!(data[4..], [0.0; 3]);
        assert!(sound.is_empty());
    }
}
