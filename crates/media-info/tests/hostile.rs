//! Damaged and dishonest files: an answer or a clean error, always quickly and never a crash.

use nearfold_media_info::{Limits, MediaInfo, Reason, read};
use std::cell::Cell;
use std::fs;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::{Duration, Instant};

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .map(|entry| (entry.file_name().into_string().unwrap(), entry.path()))
        .filter(|(name, _)| {
            !name.starts_with('.') && !name.ends_with(".md") && !name.ends_with(".sh")
        })
        .map(|(name, path)| (name, fs::read(path).unwrap()))
        .collect();
    files.sort();
    assert_eq!(files.len(), 22);
    files
}

fn check(name: &str, bytes: &[u8]) -> Result<MediaInfo, Reason> {
    let limits = Limits {
        tracks: 4,
        tag_letters: 50,
        ..Limits::default()
    };
    let started = Instant::now();
    let result = read(Cursor::new(bytes), &limits, &|| false);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{name} was slow"
    );
    assert_ne!(result, Err(Reason::Internal), "{name} caused a panic");
    if let Ok(info) = &result {
        assert!(info.video.len() <= 4 && info.audio.len() <= 4, "{name}");
        let tags = &info.tags;
        for tag in [
            &tags.title,
            &tags.artist,
            &tags.album,
            &tags.date,
            &tags.genre,
        ] {
            assert!(
                tag.as_ref().is_none_or(|tag| tag.chars().count() <= 52),
                "{name}"
            );
        }
    }
    result
}

#[test]
fn cut_off_files_are_marked_where_the_format_allows_it() {
    for (name, bytes) in fixtures() {
        for length in 0..bytes.len() {
            // Every place in the descriptions, and some in the sound and pictures.
            if length > 4096 && length < bytes.len() - 2048 && length % 97 != 0 {
                continue;
            }
            let _ = check(&name, &bytes[..length]);
        }
        let half = check(&name, &bytes[..bytes.len() / 2]);
        // In these, nothing at the start says where the end should be.
        let cannot_tell = [
            "unknown",
            "fragments",
            ".mp3",
            ".ogg",
            ".oga",
            ".opus",
            ".flac",
        ];
        if !cannot_tell.iter().any(|part| name.contains(part))
            && let Ok(info) = half
        {
            assert!(info.incomplete, "{name}");
        }
    }
}

#[test]
fn changed_bytes_cause_no_crash() {
    let mut random = 1_u32;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    };
    for (name, bytes) in fixtures() {
        // The descriptions are at the start or the end.
        for at in (0..bytes.len().min(3000)).chain(bytes.len().saturating_sub(3000)..bytes.len()) {
            let mut changed = bytes.clone();
            changed[at] = [0, 0xff, 0x7f, 0x80, next() as u8][at % 5];
            let _ = check(&name, &changed);
        }
        for _ in 0..500 {
            let mut changed = bytes.clone();
            for _ in 0..8 {
                let at = next() as usize % changed.len().min(2000);
                changed[at] = next() as u8;
            }
            let _ = check(&name, &changed);
        }
    }
}

#[test]
fn the_hostile_files_of_other_formats_are_refused() {
    for file in nearfold_hostile_corpus::all() {
        assert!(check(file.path, &file.bytes).is_err(), "{}", file.path);
    }
}

fn bytes_of(name: &str) -> Vec<u8> {
    let mut files = fixtures();
    let place = files.iter().position(|(found, _)| found == name).unwrap();
    files.swap_remove(place).1
}

/// A box or chunk in the way of MP4.
fn mp4_box(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let size = (content.len() as u32 + 8).to_be_bytes();
    [&size[..], name, content].concat()
}

#[test]
fn lists_that_never_end_stop_at_the_limits() {
    let start = mp4_box(b"ftyp", b"isom\0\0\0\0");
    let empty = mp4_box(b"free", b"").repeat(2_000_000);
    let movie = [start.clone(), mp4_box(b"moov", &empty)].concat();
    assert_eq!(check("boxes", &movie), Err(Reason::TooManyEntries));

    // Each step reads from another place, so that the buffer does not help.
    let apart = mp4_box(b"free", &[0; 5000]).repeat(10_000);
    let result = check("apart", &[start, apart].concat());
    assert_eq!(result, Err(Reason::TooManyEntries));

    // Every one of these claims to have four billion entries.
    let mut flac = b"fLaC\x84\0\0\x08".to_vec();
    flac.extend([0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
    flac.extend(vec![0; 4 << 20]);
    assert!(check("comments", &flac).is_err());
}

#[test]
fn sizes_that_do_not_fit_are_damage() {
    let huge = [b"\0\0\0\x01ftypisom".as_slice(), &[0xff; 8], &[0; 64]].concat();
    assert_eq!(check("box", &huge), Err(Reason::Damaged));
    let mut tag = b"ID3\x04\0\0\x7f\x7f\x7f\x7f".to_vec();
    tag.extend([0; 100]);
    assert_eq!(check("id3", &tag), Err(Reason::Damaged));
}

#[test]
fn an_index_that_points_to_itself_ends() {
    let mut file = bytes_of("h265-flac.mkv");
    // Every place in the index becomes the start of the segment, where the index itself is.
    let mark = [0x53, 0xac];
    let places: Vec<_> = (0..500).filter(|&at| file[at..at + 2] == mark).collect();
    assert!(!places.is_empty());
    for at in places {
        let size = usize::from(file[at + 2] & 0x7f);
        file[at + 3..at + 3 + size].fill(0);
    }
    let _ = check("index", &file);
}

#[test]
fn long_tags_are_cut() {
    let mut tag = Vec::new();
    let text = [b"\x03".to_vec(), vec![b'x'; 10_000]].concat();
    tag.extend(b"TIT2");
    tag.extend([0, 0, 0x4e, 0x11, 0, 0]);
    tag.extend(text);
    let size = tag.len() as u32;
    let sizes = [21, 14, 7, 0].map(|shift| (size >> shift & 0x7f) as u8);
    let mut file = [b"ID3\x04\0\0".as_slice(), &sizes, &tag].concat();
    let sound = bytes_of("same-size.mp3");
    let old = sound[6..10]
        .iter()
        .fold(0, |sum, &byte| sum << 7 | usize::from(byte));
    file.extend(&sound[10 + old..]);
    let info = check("long tag", &file).unwrap();
    assert_eq!(info.tags.title.unwrap().chars().count(), 51);
}

#[test]
fn cancelling_and_the_time_limit_stop_at_once() {
    let file = bytes_of("h264-aac.mp4");
    let asked = Cell::new(0);
    let cancel = || asked.replace(asked.get() + 1) == 1;
    let result = read(Cursor::new(&file), &Limits::default(), &cancel);
    assert_eq!(result, Err(Reason::Cancelled));
    let limits = Limits {
        time: Duration::ZERO,
        ..Limits::default()
    };
    assert_eq!(
        read(Cursor::new(&file), &limits, &|| false),
        Err(Reason::TimedOut)
    );
}

/// Counts what is read, and fails after a while.
struct Counting<'a> {
    file: Cursor<&'a [u8]>,
    read: &'a Cell<usize>,
    most: usize,
}

impl Read for Counting<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = self.file.read(out)?;
        self.read.set(self.read.get() + count);
        if self.read.get() > self.most {
            return Err(io::Error::other("the disk failed"));
        }
        Ok(count)
    }
}

impl Seek for Counting<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

#[test]
fn sound_and_pictures_are_skipped_and_disk_errors_are_told_apart() {
    // 100 MB between the start and the description.
    let file = bytes_of("h264-aac.mp4");
    let start = mp4_box(b"ftyp", b"isom\0\0\0\0");
    let movie = file.windows(4).position(|name| name == b"moov").unwrap() - 4;
    let large = [
        start,
        mp4_box(b"mdat", &vec![7; 100 << 20]),
        file[movie..].to_vec(),
    ]
    .concat();
    let count = Cell::new(0);
    let input = |most| Counting {
        file: Cursor::new(&large),
        read: &count,
        most,
    };
    let info = read(input(usize::MAX), &Limits::default(), &|| false).unwrap();
    assert_eq!(info.video[0].resolution, Some((64, 48)));
    assert!(count.get() < 64 << 10, "{}", count.get());

    count.set(0);
    let result = read(input(5000), &Limits::default(), &|| false);
    assert_eq!(result, Err(Reason::Unreadable));
}
