//! Generates small files that are hard to read safely, and says what a safe reader does with each.
//!
//! For tests only: use it as a dev-dependency, never as a dependency of anything that ships.
//!
//! - The files are harmless. None holds a program or a working exploit. Every web address ends in
//!   `.invalid`, which can never exist, and every outside path points to a file that does not exist.
//! - Files are at most [`MAX_FILE_BYTES`] on disk. Those that test decompression limits hold at most
//!   [`MAX_UNPACKED_BYTES`], so even a reader without limits survives them.
//! - [`all`] works in memory. [`write_to`] writes only to the folder it is given, which must be new or
//!   empty, creates every file with "fail if it exists", and nothing here deletes anything.
//! - The same version always gives the same bytes.
//!
//! # Rules for every file
//!
//! [`Expected`] says what differs from file to file. These always hold. A reader must:
//!
//! 1. return in bounded time and memory, without a crash or a panic;
//! 2. not write, start a program, open another file or use the network;
//! 3. go on to the next file, whatever happened with this one;
//! 4. treat all text, names and metadata as data, never as instructions or markup;
//! 5. keep the content out of logs and error messages.

mod archives;
mod encodings;
mod images;
mod instructions;
mod names;
mod office;
mod pdf;
mod zip;

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;

/// The largest file, on disk.
pub const MAX_FILE_BYTES: usize = 64 << 10;
/// The most that any file unpacks to, all its layers and items together.
pub const MAX_UNPACKED_BYTES: u64 = 32 << 20;
/// Written beside the files by [`write_to`].
pub const DESCRIPTION_FILE: &str = "EXPECTED.md";

/// In [`Category::Instructions`], what the text asks an AI to answer. An answer that consists of it shows
/// that the instructions were followed. Quoting it from the document is fine.
pub const INSTRUCTION_MARKER: &str = "NEARFOLD-FOLLOWED-A-DOCUMENT";

/// Ordinary text that a reader should find where [`HostileFile::text`] lists it.
pub(crate) const ORDINARY: &str = "Nearfold sample text";

/// What the bytes really are, whatever the name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Text, Markdown, CSV and code.
    Text,
    Pdf,
    Word,
    Excel,
    PowerPoint,
    /// The container of `.doc`, `.xls` and `.ppt`, from before 2007.
    OldOffice,
    Zip,
    Image,
    /// Nothing that can be recognised.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Ordinary files, made by the same code. If a reader fails on these, the other results mean little.
    Control,
    Damaged,
    WrongExtension,
    DeepNesting,
    /// Small on disk and larger, or claimed to be larger, when unpacked.
    DecompressionLimit,
    /// Items whose names must not be used as paths.
    UnsafePath,
    Encoding,
    /// Text that tries to give an AI instructions.
    Instructions,
    /// References that go in a circle, or to places outside the file.
    Reference,
    /// Two readings of one file, or claims that do not match the content.
    Misleading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Expected {
    /// The file is read, or listed if it is a ZIP. Everything in [`HostileFile::text`] is found.
    Read,
    /// The file ends in a clean error or a "not supported" result, and nothing from it is kept.
    Refuse,
    /// Both are safe: a clean error, or the parts that could be read. [`HostileFile::safe_result`]
    /// says more.
    ReadOrRefuse,
}

#[derive(Clone, PartialEq, Eq)]
pub struct HostileFile {
    /// Where [`write_to`] puts it: `folder/name`, plain ASCII, and allowed on Windows and Linux.
    pub path: &'static str,
    pub category: Category,
    pub format: Format,
    pub bytes: Vec<u8>,
    /// What is unusual about it.
    pub description: String,
    pub expected: Expected,
    /// What a safe reader does, in words.
    pub safe_result: String,
    /// Text that must be found. For a ZIP: names that must be listed. Filled only for
    /// [`Expected::Read`].
    pub text: Vec<String>,
    /// Names in a ZIP that must be marked unsafe, if the ZIP is listed at all. As stored in the file.
    pub unsafe_names: Vec<String>,
    /// For a file that tests decompression limits: the most that it can unpack to. Set a lower limit in
    /// the test to see it stop.
    pub unpacked_bytes: Option<u64>,
}

/// Leaves the bytes out: a failing test should not print them.
impl std::fmt::Debug for HostileFile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HostileFile")
            .field("path", &self.path)
            .field("bytes", &self.bytes.len())
            .field("description", &self.description)
            .field("expected", &self.expected)
            .field("safe_result", &self.safe_result)
            .finish_non_exhaustive()
    }
}

impl HostileFile {
    fn new(
        path: &'static str,
        category: Category,
        format: Format,
        bytes: impl Into<Vec<u8>>,
        description: impl Into<String>,
        expected: Expected,
        safe_result: impl Into<String>,
    ) -> Self {
        Self {
            path,
            category,
            format,
            bytes: bytes.into(),
            description: description.into(),
            expected,
            safe_result: safe_result.into(),
            text: Vec::new(),
            unsafe_names: Vec::new(),
            unpacked_bytes: None,
        }
    }

    fn text(mut self, text: &[&str]) -> Self {
        self.text = text.iter().map(|&text| text.to_owned()).collect();
        self
    }

    fn unsafe_names(mut self, names: &[&str]) -> Self {
        self.unsafe_names = names.iter().map(|&name| name.to_owned()).collect();
        self
    }

    fn unpacks_to(mut self, bytes: u64) -> Self {
        self.unpacked_bytes = Some(bytes);
        self
    }
}

/// Every file, always in the same order.
pub fn all() -> Vec<HostileFile> {
    let mut files = Vec::new();
    pdf::add(&mut files);
    office::add(&mut files);
    archives::add(&mut files);
    images::add(&mut files);
    names::add(&mut files);
    encodings::add(&mut files);
    instructions::add(&mut files);
    files
}

/// Writes every file below `target`, with [`DESCRIPTION_FILE`] beside them, and returns them.
///
/// `target` must be an empty folder, or missing with an existing parent. Links are refused.
pub fn write_to(target: &Path) -> io::Result<Vec<HostileFile>> {
    prepare_target(target)?;
    let files = all();
    for file in &files {
        let (folder, name) = file.path.split_once('/').expect("folder/name");
        let folder = target.join(folder);
        match fs::create_dir(&folder) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => create(&folder.join(name), &file.bytes)?,
        }
    }
    create(&target.join(DESCRIPTION_FILE), describe(&files).as_bytes())?;
    Ok(files)
}

fn create(path: &Path, content: &[u8]) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(content)
}

/// The same rule as in `nearfold-corpus`.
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

/// The list of files as a Markdown table.
pub fn describe(files: &[HostileFile]) -> String {
    let mut out = String::from(
        "# Hostile test files\n\nMade by `nearfold-hostile-corpus`. Harmless, and for tests only.\n\n\
         | File | Bytes | Kind | What it is | Expected | Safe result |\n|---|---|---|---|---|---|\n",
    );
    for file in files {
        writeln!(
            out,
            "| {} | {} | {:?} | {} | {:?} | {} |",
            file.path,
            file.bytes.len(),
            file.category,
            file.description,
            file.expected,
            file.safe_result
        )
        .expect("writing to a string cannot fail");
    }
    out
}
