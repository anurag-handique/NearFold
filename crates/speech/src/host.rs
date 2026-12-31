//! Locks itself down, loads sherpa-onnx, and turns the sound it is sent into text.

use nearfold_model_runner::{Failure, platform};
use nearfold_speech::library::{Library, Recognizer, SpeechFinder};
use nearfold_speech::wire::{Reply, Request, Setup, read_line, write_line};
use nearfold_speech::{LONGEST_SECONDS, SPEECH_FINDER};
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::exit;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

const LONGEST_REQUEST: u64 = 1 << 20;
/// What both models listen to.
const RATE: u32 = 16_000;
/// Microphones and recordings have between 8,000 and 192,000 samples a second.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=400_000;
/// Speech is looked for in steps of this many samples, as the finder was made for.
const STEP: usize = 512;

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
    let (give, sounds) = channel();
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
                    if give.send(Sound { id, rate, samples }).is_err() {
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
            serve(&recognizer, &finder, &sounds, &cancelled)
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

fn serve(
    recognizer: &Recognizer,
    finder: &SpeechFinder,
    sounds: &Receiver<Sound>,
    cancelled: &AtomicU64,
) -> ! {
    for Sound { id, rate, samples } in sounds {
        let is_cancelled = || cancelled.load(Ordering::Relaxed) == id;
        let samples = if rate == RATE {
            samples
        } else {
            finder.library().resample(&samples, rate, RATE)
        };
        finder.reset();
        let tell = |finder: &SpeechFinder| {
            while let Some((start, speech)) = finder.next() {
                if is_cancelled() {
                    return;
                }
                let text = recognizer.text(RATE, &speech);
                let ms = |samples: usize| samples as u64 * 1000 / u64::from(RATE);
                if !text.is_empty() {
                    say(&Reply::Heard {
                        id,
                        start_ms: ms(start),
                        end_ms: ms(start + speech.len()),
                        text,
                    });
                }
            }
        };
        for step in samples.chunks(STEP) {
            if is_cancelled() {
                break;
            }
            finder.listen(step);
            tell(finder);
        }
        finder.finish();
        tell(finder);
        say(&if is_cancelled() {
            Reply::Failed {
                id,
                failure: Failure::Cancelled,
            }
        } else {
            Reply::Done { id }
        });
    }
    exit(0);
}
