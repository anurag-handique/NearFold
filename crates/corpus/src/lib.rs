//! Generates repeatable test folders.
//!
//! The same seed and file count give the same names, contents and modified times. The generator
//! writes only to a new or empty folder, creates every file with "fail if it exists", and contains
//! no code that deletes anything.

mod awkward;
mod random;

use random::Random;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The smallest folder that has room for every awkward file and some ordinary ones.
pub const MIN_FILES: usize = 100;
/// A guard against a mistyped number filling the disk.
pub const MAX_FILES: usize = 1_000_000;

const FILES_PER_FOLDER: usize = 40;
/// 1 January 2015 to 1 January 2026, in seconds since 1970.
const MODIFIED_RANGE: (u64, u64) = (1_420_070_400, 1_767_225_600);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Regular files, including the awkward ones. Always the number asked for.
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    /// Links that point back to their own folder: 1, or 0 when the system refused.
    pub links: usize,
    /// Awkward items this system would not create, with the reason.
    pub skipped: Vec<String>,
}

/// Fills `target` with exactly `files` files.
pub fn generate(target: &Path, files: usize, seed: u64) -> io::Result<Summary> {
    if !(MIN_FILES..=MAX_FILES).contains(&files) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the number of files must be between {MIN_FILES} and {MAX_FILES}"),
        ));
    }
    prepare_target(target)?;
    let mut writer = Writer {
        root: target.to_path_buf(),
        summary: Summary::default(),
    };
    awkward::write(&mut writer)?;
    let ordinary = files - writer.summary.files;
    write_ordinary(&mut writer, ordinary, seed)?;
    Ok(writer.summary)
}

/// Accepts a missing folder whose parent exists, or an existing empty one. Refuses links.
fn prepare_target(target: &Path) -> io::Result<()> {
    let refuse = |why: &str| {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("refusing to write to {}: {why}", target.display()),
        ))
    };
    match fs::symlink_metadata(target) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir(target),
        Err(error) => Err(error),
        Ok(found) if found.is_symlink() => refuse("it is a link"),
        Ok(found) if !found.is_dir() => refuse("it is not a folder"),
        Ok(_) if fs::read_dir(target)?.next().is_some() => refuse("it is not empty"),
        Ok(_) => Ok(()),
    }
}

/// The only code that writes. Paths are always relative to the target folder.
struct Writer {
    root: PathBuf,
    summary: Summary,
}

impl Writer {
    fn folder(&mut self, relative: &Path) -> io::Result<()> {
        fs::create_dir(self.root.join(relative))?;
        self.summary.folders += 1;
        Ok(())
    }

    fn file(&mut self, relative: &Path, content: &[u8], modified: u64) -> io::Result<()> {
        let mut file: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.root.join(relative))?;
        file.write_all(content)?;
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(modified))?;
        self.summary.files += 1;
        self.summary.bytes += content.len() as u64;
        Ok(())
    }
}

const WORDS: &[&str] = &[
    "account", "agenda", "archive", "autumn", "backup", "budget", "camera", "client", "contract",
    "design", "draft", "estimate", "family", "garden", "holiday", "index", "invoice", "january",
    "kitchen", "lecture", "letter", "manual", "meeting", "music", "notes", "office", "photo",
    "plan", "project", "receipt", "recipe", "report", "review", "school", "summary", "travel",
];
const TEXT_EXTENSIONS: &[&str] = &["txt", "md", "csv", "log", "json", "rs", "html"];
const BINARY_EXTENSIONS: &[&str] = &["bin", "dat"];

fn write_ordinary(writer: &mut Writer, files: usize, seed: u64) -> io::Result<()> {
    let mut random = Random::new(seed);
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut previous: Vec<u8> = Vec::new();

    for number in 0..files {
        if number % FILES_PER_FOLDER == 0 {
            let name = format!("{}-{:05}", random.pick(WORDS), folders.len());
            // A third of the folders sit at the top; the rest go inside an earlier one.
            let folder = if folders.is_empty() || random.below(3) == 0 {
                PathBuf::from(name)
            } else {
                let parent = &folders[random.below(folders.len())];
                if parent.components().count() < 6 {
                    parent.join(name)
                } else {
                    PathBuf::from(name)
                }
            };
            writer.folder(&folder)?;
            folders.push(folder);
        }
        let folder = &folders[folders.len() - 1];

        // One file in twenty is an exact copy of the one before it, for the duplicate finder.
        let copy = !previous.is_empty() && random.below(20) == 0;
        let extension = if random.below(5) == 0 {
            random.pick(BINARY_EXTENSIONS)
        } else {
            random.pick(TEXT_EXTENSIONS)
        };
        if !copy {
            previous = if BINARY_EXTENSIONS.contains(&extension) {
                let length = 1 + random.below(4096);
                random.bytes(length)
            } else {
                text(&mut random, extension)
            };
        }
        let first = random.pick(WORDS);
        let second = random.pick(WORDS);
        let name = format!("{first} {second} {number:06}.{extension}");
        let (from, to) = MODIFIED_RANGE;
        let modified = from + random.next() % (to - from);
        writer.file(&folder.join(name), &previous, modified)?;
    }
    Ok(())
}

fn text(random: &mut Random, extension: &str) -> Vec<u8> {
    let count = 5 + random.below(200);
    let words: Vec<&str> = (0..count).map(|_| random.pick(WORDS)).collect();
    let body = match extension {
        "json" => format!("{{\"words\": \"{}\"}}\n", words.join(" ")),
        "csv" => format!("first,second\n{}\n", rows(&words, ",")),
        "html" => format!("<!doctype html>\n<p>{}</p>\n", words.join(" ")),
        "md" => format!("# {}\n\n{}\n", words[0], rows(&words, " ")),
        "rs" => format!("// {}\n", words.join(" ")),
        _ => format!("{}\n", rows(&words, " ")),
    };
    body.into_bytes()
}

fn rows(words: &[&str], separator: &str) -> String {
    let rows: Vec<String> = words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair.join(separator))
        .collect();
    rows.join("\n")
}
