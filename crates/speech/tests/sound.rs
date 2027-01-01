//! Sound out of made-up files. ffmpeg made those in `sounds/`: a tone of 500 Hz for two seconds.

use nearfold_speech::LONGEST_RECORDING_SECONDS;
use nearfold_speech::sound::{Block, End, play};
use std::fs;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Instant;
use symphonia::core::io::MediaSource;

fn file(name: &str) -> Vec<u8> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/sounds");
    fs::read(folder.join(name)).unwrap()
}

/// How it ended, how many seconds there were, and the pitch: half of how often the sound crosses zero.
fn heard(bytes: Vec<u8>) -> (End, f64, f64) {
    let (mut seconds, mut crossings, mut last) = (0.0, 0, 0.0);
    let end = play(Box::new(Cursor::new(bytes)), &mut |block: Block<'_>| {
        seconds += block.samples.len() as f64 / f64::from(block.rate);
        for &sample in block.samples {
            if sample.abs() > 0.02 {
                crossings += usize::from(sample * last < 0.0);
                last = sample;
            }
        }
        true
    });
    (end, seconds, crossings as f64 / 2.0 / seconds.max(0.001))
}

const ALL: [&str; 8] = [
    "message.ogg",
    "web.webm",
    "phone.m4a",
    "tune.mp3",
    "old.ogg",
    "studio.flac",
    "plain.wav",
    "film.mp4",
];

#[test]
fn every_usual_format_gives_its_sound() {
    for name in ALL {
        let (end, seconds, pitch) = heard(file(name));
        assert_eq!(end, End::Complete, "{name}");
        assert!((1.9..2.2).contains(&seconds), "{name}: {seconds}");
        assert!((450.0..550.0).contains(&pitch), "{name}: {pitch}");
    }
}

#[test]
fn files_without_sound_are_told_apart() {
    let none = End::NoSound;
    assert_eq!(heard(file("silent.mp4")).0, none);
    assert_eq!(heard(Vec::new()).0, none);
    assert_eq!(heard(b"This is a letter and no song.".repeat(500)).0, none);
}

#[test]
fn a_file_that_was_cut_off_is_not_called_complete() {
    for name in ["message.ogg", "tune.mp3", "plain.wav"] {
        let mut bytes = file(name);
        bytes.truncate(bytes.len() / 3);
        let (end, seconds, _) = heard(bytes);
        assert_ne!(end, End::Complete, "{name}");
        assert!(seconds < 1.5, "{name}: {seconds}");
    }
}

/// Every file with bytes changed, in a way that is the same each time. None may crash or hang.
#[test]
fn damaged_files_do_no_harm() {
    let begin = Instant::now();
    let mut chance: u64 = 7;
    let mut next = |below: usize| {
        chance = chance
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (chance >> 33) as usize % below
    };
    for name in ALL {
        let good = file(name);
        for round in 0..40 {
            let mut bytes = good.clone();
            // The front holds the lengths and offsets.
            let within = if round % 2 == 0 {
                bytes.len().min(600)
            } else {
                bytes.len()
            };
            for _ in 0..=round / 4 {
                let at = next(within);
                bytes[at] = next(256) as u8;
            }
            let (_, seconds, _) = heard(bytes);
            assert!(
                seconds <= LONGEST_RECORDING_SECONDS as f64 + 60.0,
                "{name}: {seconds}"
            );
        }
    }
    println!("320 damaged files in {:?}", begin.elapsed());
}

/// A recording of eleven hours that is made while it is read.
struct Endless {
    head: Vec<u8>,
    size: u64,
    at: u64,
}

impl Read for Endless {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = out.len().min((self.size - self.at) as usize);
        out[..count].fill(128);
        if let Some(head) = self.head.get(self.at as usize..) {
            let part = head.len().min(count);
            out[..part].copy_from_slice(&head[..part]);
        }
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Endless {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.at = match to {
            SeekFrom::Start(at) => at,
            SeekFrom::End(by) => self.size.saturating_add_signed(by),
            SeekFrom::Current(by) => self.at.saturating_add_signed(by),
        }
        .min(self.size);
        Ok(self.at)
    }
}

impl MediaSource for Endless {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.size)
    }
}

#[test]
fn a_recording_of_many_hours_stops_at_the_limit() {
    let length: u32 = 11 * 3600 * 8000;
    let mut head = file("plain.wav");
    let data = head.windows(4).position(|four| four == b"data").unwrap();
    head.truncate(data + 8);
    head[data + 4..].copy_from_slice(&length.to_le_bytes());
    head[4..8].copy_from_slice(&(length + data as u32).to_le_bytes());
    let size = head.len() as u64 + u64::from(length);
    let begin = Instant::now();
    let (mut seconds, mut most) = (0.0, 0);
    let end = play(Box::new(Endless { head, size, at: 0 }), &mut |block| {
        seconds += block.samples.len() as f64 / f64::from(block.rate);
        most = most.max(block.samples.len());
        true
    });
    println!("{seconds} s in {:?}", begin.elapsed());
    assert_eq!(end, End::Partial);
    let limit = LONGEST_RECORDING_SECONDS as f64;
    assert!((limit..limit + 60.0).contains(&seconds));
    // Never the whole recording at once.
    assert!(most < 8000 * 30, "{most}");
}
