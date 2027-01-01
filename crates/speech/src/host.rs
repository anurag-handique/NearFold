//! Locks itself down, loads sherpa-onnx, and turns the sound it is sent into text.

use nearfold_model_runner::{Failure, platform};
use nearfold_speech::level::Leveller;
use nearfold_speech::library::{Library, Recognizer, SpeechFinder};
use nearfold_speech::sound::{self, End};
use nearfold_speech::wire::{MOST_BYTES, Reply, Request, Setup, read_line, write_line};
use nearfold_speech::{LONGEST_SECONDS, SPEECH_FINDER};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::exit;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use symphonia::core::io::MediaSource;

const LONGEST_REQUEST: u64 = 1 << 20;
/// What both models listen to.
const RATE: u32 = 16_000;
/// Microphones and recordings have between 8,000 and 192,000 samples a second.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=400_000;
/// Speech is looked for in steps of this many samples, as the finder was made for.
const STEP: usize = 512;
/// Parts of a recording that are kept, of `MOST_BYTES` each.
const PARTS: usize = 6;

enum Work {
    Sound(Sound),
    File(Remote),
}

struct Sound {
    id: u64,
    rate: u32,
    samples: Vec<f32>,
}

/// Never returns. The app ends this process by closing its input, or by force.
pub fn run() -> ! {
    // Before this process opens anything itself.
    if platform::prepare_host().is_err() {
        fail(Failure::NotConfined);
    }
    let mut input = BufReader::new(io::stdin());
    let Some(Request::Setup(setup)) = read_line(&mut input, LONGEST_REQUEST) else {
        exit(1);
    };
    let (give, work) = channel();
    let (give_bytes, bytes) = channel();
    let bytes = Arc::new(Mutex::new(bytes));
    let cancelled = Arc::new(AtomicU64::new(0));
    let cancel = Arc::clone(&cancelled);
    thread::spawn(move || {
        while let Some(request) = read_line(&mut input, LONGEST_REQUEST) {
            match request {
                Request::Cancel { id } => cancel.store(id, Ordering::Relaxed),
                Request::Hear { id, rate, count } => {
                    let Some(samples) = read_samples(&mut input, rate, count) else {
                        break;
                    };
                    if give.send(Work::Sound(Sound { id, rate, samples })).is_err() {
                        break;
                    }
                }
                Request::Transcribe { id, size } => {
                    let remote = Remote {
                        id,
                        size,
                        at: 0,
                        bytes: Arc::clone(&bytes),
                        parts: VecDeque::new(),
                    };
                    if give.send(Work::File(remote)).is_err() {
                        break;
                    }
                }
                Request::Bytes { count } => {
                    let mut part = vec![0; count.min(MOST_BYTES)];
                    if count > MOST_BYTES
                        || input.read_exact(&mut part).is_err()
                        || give_bytes.send(part).is_err()
                    {
                        break;
                    }
                }
                Request::Setup(_) => break,
            }
        }
        // The app has gone or wants this to end.
        exit(0);
    });
    match open(&setup) {
        Ok((recognizer, finder)) => {
            say(&Reply::Ready);
            serve(&recognizer, &finder, &work, &cancelled)
        }
        Err(failure) => fail(failure),
    }
}

fn read_samples(input: &mut impl BufRead, rate: u32, count: usize) -> Option<Vec<f32>> {
    if !RATES.contains(&rate) || count > LONGEST_SECONDS * rate as usize {
        return None;
    }
    let mut bytes = vec![0; count * 2];
    input.read_exact(&mut bytes).ok()?;
    let (pairs, _) = bytes.as_chunks();
    Some(
        pairs
            .iter()
            .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0)
            .collect(),
    )
}

fn say(reply: &Reply) {
    if write_line(&mut io::stdout().lock(), reply).is_err() {
        exit(0);
    }
}

fn fail(failure: Failure) -> ! {
    say(&Reply::NotReady(failure));
    exit(1);
}

fn open(setup: &Setup) -> Result<(Recognizer, SpeechFinder), Failure> {
    let libraries = Path::new(&setup.libraries);
    let model = Path::new(&setup.model);
    platform::confine_reading(libraries, model, setup.memory_bytes)?;
    let library = Library::open(libraries)?;
    // The library gets names without a folder, because on Windows it cannot open a path with letters such as
    // those of Hindi, which the folder of a user can have.
    let enter = |folder| std::env::set_current_dir(folder).map_err(|_| Failure::ModelUnreadable);
    enter(libraries)?;
    let finder = SpeechFinder::new(&library, SPEECH_FINDER).ok_or(Failure::NotAvailable)?;
    enter(model)?;
    let files: Vec<&str> = setup.files.iter().map(String::as_str).collect();
    let threads = i32::try_from(setup.threads).unwrap_or(2);
    let recognizer = Recognizer::new(&library, setup.kind, &files, threads);
    Ok((recognizer.ok_or(Failure::ModelNotLoaded)?, finder))
}

/// Speech that has ended is turned into text and told. `cancelled` stops that.
fn tell(recognizer: &Recognizer, finder: &SpeechFinder, id: u64, cancelled: &dyn Fn() -> bool) {
    let ms = |samples: usize| samples as u64 * 1000 / u64::from(RATE);
    while let Some((start, speech)) = finder.next() {
        if cancelled() {
            return;
        }
        let text = recognizer.text(RATE, &speech);
        if !text.is_empty() {
            say(&Reply::Heard {
                id,
                start_ms: ms(start),
                end_ms: ms(start + speech.len()),
                text,
            });
        }
    }
}

fn hear(recognizer: &Recognizer, finder: &SpeechFinder, sound: Sound, cancelled: &AtomicU64) {
    let Sound { id, rate, samples } = sound;
    let is_cancelled = || cancelled.load(Ordering::Relaxed) == id;
    let mut samples = if rate == RATE {
        samples
    } else {
        finder.library().resample(&samples, rate, RATE)
    };
    Leveller::default().level(&mut samples);
    finder.reset();
    for step in samples.chunks(STEP) {
        if is_cancelled() {
            break;
        }
        finder.listen(step);
        tell(recognizer, finder, id, &is_cancelled);
    }
    finder.finish();
    tell(recognizer, finder, id, &is_cancelled);
    say(&if is_cancelled() {
        Reply::Failed {
            id,
            failure: Failure::Cancelled,
        }
    } else {
        Reply::Done { id }
    });
}

/// The app ends this process to cancel it.
fn transcribe(recognizer: &Recognizer, finder: &SpeechFinder, remote: Remote) {
    let id = remote.id;
    let never = || false;
    finder.reset();
    let mut done = 0;
    let mut left: Vec<f32> = Vec::new();
    let mut leveller = Leveller::default();
    let end = sound::play(Box::new(remote), &mut |block| {
        let mut sound = if block.rate == RATE {
            block.samples.to_vec()
        } else if RATES.contains(&block.rate) {
            finder.library().resample(block.samples, block.rate, RATE)
        } else {
            return false;
        };
        leveller.level(&mut sound);
        left.append(&mut sound);
        done += block.samples.len() as u64 * 1000 / u64::from(block.rate);
        let whole = left.len() / STEP * STEP;
        for step in left[..whole].chunks(STEP) {
            finder.listen(step);
            tell(recognizer, finder, id, &never);
        }
        left.drain(..whole);
        say(&Reply::Progress {
            id,
            done_ms: done,
            total_ms: block.total_ms,
        });
        true
    });
    finder.listen(&left);
    finder.finish();
    tell(recognizer, finder, id, &never);
    say(&if end == End::NoSound {
        Reply::NoSound { id }
    } else {
        Reply::Transcribed {
            id,
            complete: end == End::Complete,
        }
    });
}

fn serve(
    recognizer: &Recognizer,
    finder: &SpeechFinder,
    work: &Receiver<Work>,
    cancelled: &AtomicU64,
) -> ! {
    for work in work {
        match work {
            Work::Sound(sound) => hear(recognizer, finder, sound, cancelled),
            Work::File(remote) => transcribe(recognizer, finder, remote),
        }
    }
    exit(0);
}

/// A recording that stays with the app, which hands over its bytes.
struct Remote {
    id: u64,
    size: u64,
    at: u64,
    bytes: Arc<Mutex<Receiver<Vec<u8>>>>,
    /// The parts that were read last. A video has its sound and its index in different places.
    parts: VecDeque<(u64, Vec<u8>)>,
}

impl Remote {
    fn part(&mut self, start: u64) -> io::Result<&[u8]> {
        if let Some(place) = self.parts.iter().position(|(at, _)| *at == start) {
            self.parts.swap(0, place);
        } else {
            say(&Reply::Want {
                id: self.id,
                at: start,
                count: MOST_BYTES,
            });
            let given = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
            let part = given.recv().map_err(|_| io::ErrorKind::BrokenPipe)?;
            drop(given);
            self.parts.truncate(PARTS - 1);
            self.parts.push_front((start, part));
        }
        Ok(&self.parts[0].1)
    }
}

impl Read for Remote {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.size || out.is_empty() {
            return Ok(0);
        }
        let start = self.at / MOST_BYTES as u64 * MOST_BYTES as u64;
        let skip = (self.at - start) as usize;
        let part = self.part(start)?;
        let rest = part.get(skip..).unwrap_or_default();
        let count = rest.len().min(out.len());
        out[..count].copy_from_slice(&rest[..count]);
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Remote {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.size.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

impl MediaSource for Remote {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.size)
    }
}
