//! ARC-03: unpacks chosen items to a folder, after the person has seen the plan and approved it.

use crate::guard::Guard;
use crate::item::{Broken, Items, Next, list};
use crate::platform::Mark;
use crate::types::{Limits, Reason};
use nearfold_extract_office::ZipEntry;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The longest name of a file or folder on Windows and Linux.
const LONGEST_NAME: usize = 255;
const DEEPEST: usize = 100;

/// The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct UnpackLimits {
    /// For listing the ZIP.
    pub list: Limits,
    /// Written to disk, all items together.
    pub bytes: u64,
    /// For unpacking everything.
    pub time: Duration,
}

impl Default for UnpackLimits {
    fn default() -> Self {
        Self {
            list: Limits::default(),
            bytes: 64 << 30,
            time: Duration::from_secs(60 * 60),
        }
    }
}

/// Why nothing was planned, or why unpacking ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The ZIP itself.
    Zip(Reason),
    /// The folder is no folder, or neither it nor the folder around it exists.
    Folder,
    /// The ZIP is not the one that was planned. Plan again.
    Changed,
}

impl From<Reason> for Error {
    fn from(reason: Reason) -> Self {
        Self::Zip(reason)
    }
}

/// Why an item will not be unpacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Problem {
    /// The name could leave the folder, means something special on Windows, or has hidden letters that
    /// change how it reads.
    UnsafeName,
    /// A link. It could lead anywhere.
    Link,
    Password,
    /// Another chosen item would be written to the same place. Neither is, because one of them would be lost.
    SameName,
    /// Something with this name is there already. It is never replaced.
    Exists,
    /// A folder on the way is a link, a junction or a file.
    Blocked,
    /// The name is too long, or inside too many folders.
    TooLong,
}

/// One chosen item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Position in the list of [`list_zip`](nearfold_extract_office::list_zip), from 0.
    pub number: usize,
    /// Where it goes, below the folder, with `/` in between. Empty when the name is unsafe.
    pub path: String,
    pub size: u64,
    pub folder: bool,
    /// Set when the item will be left out.
    pub problem: Option<Problem>,
    name: String,
}

/// What [`unpack`] will do. Show it before asking for approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The true path of the folder.
    pub folder: PathBuf,
    /// The folder does not exist yet and will be made.
    pub new_folder: bool,
    pub items: Vec<Planned>,
    /// Bytes that will be written.
    pub size: u64,
}

/// Works out where the items that `chosen` picks would go. Changes nothing.
///
/// `folder` must exist, or the folder around it must. `chosen` gets the position in the list, from 0. To
/// choose a folder of the ZIP, choose everything whose name starts with it.
pub fn plan(
    mut input: impl Read + Seek,
    folder: &Path,
    limits: &UnpackLimits,
    cancelled: &dyn Fn() -> bool,
    chosen: &dyn Fn(usize, &ZipEntry) -> bool,
) -> Result<Plan, Error> {
    // First, because it costs least.
    resolve(folder)?;
    let entries = list(&mut input, &limits.list, cancelled)?;
    plan_listed(entries, folder, limits.bytes, cancelled, chosen)
}

/// The same for a list that was already made by [`list_zip`](nearfold_extract_office::list_zip), perhaps in
/// another process. `most` is how many bytes may be written.
pub fn plan_listed(
    entries: Vec<ZipEntry>,
    folder: &Path,
    most: u64,
    cancelled: &dyn Fn() -> bool,
    chosen: &dyn Fn(usize, &ZipEntry) -> bool,
) -> Result<Plan, Error> {
    let (folder, new_folder) = resolve(folder)?;
    let mut items: Vec<Planned> = entries
        .into_iter()
        .enumerate()
        .filter(|(number, entry)| chosen(*number, entry))
        .map(|(number, entry)| item(number, entry))
        .collect();
    mark_same_names(&mut items);
    let mut size = 0_u64;
    for item in &mut items {
        if cancelled() {
            return Err(Reason::Cancelled.into());
        }
        if item.problem.is_none() && !new_folder {
            item.problem = in_the_way(&folder, item);
        }
        if item.problem.is_none() {
            size = size.saturating_add(item.size);
        }
    }
    if size > most {
        return Err(Reason::TooLarge.into());
    }
    Ok(Plan {
        folder,
        new_folder,
        items,
        size,
    })
}

/// The true path of the folder, and whether it has to be made. On Windows this is the long form, in which
/// names have no special meaning and may be longer than 260 characters.
fn resolve(folder: &Path) -> Result<(PathBuf, bool), Error> {
    if !folder.is_absolute() {
        return Err(Error::Folder);
    }
    match fs::canonicalize(folder) {
        Ok(path) if path.is_dir() => Ok((path, false)),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let name = folder.file_name().and_then(|name| name.to_str());
            let name = name.filter(|name| is_plain(name)).ok_or(Error::Folder)?;
            let around = folder.parent().ok_or(Error::Folder)?;
            let around = fs::canonicalize(around).map_err(|_| Error::Folder)?;
            let path = around.join(name);
            // A link that leads nowhere also counts as "not found".
            let free =
                fs::symlink_metadata(&path).is_err_and(|error| error.kind() == ErrorKind::NotFound);
            if around.is_dir() && free {
                Ok((path, true))
            } else {
                Err(Error::Folder)
            }
        }
        _ => Err(Error::Folder),
    }
}

/// A second look at each name, besides `unsafe_name`, because this one is used as a path.
fn is_plain(part: &str) -> bool {
    !part.ends_with(['.', ' '])
        && !part.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        && !part.chars().any(|c| {
            // The second group turns the reading direction, so that `fdp.exe` can look like `exe.pdf`.
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn item(number: usize, entry: ZipEntry) -> Planned {
    let parts: Vec<&str> = entry
        .name
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let too_long = parts.len() > DEEPEST
        || parts
            .iter()
            .any(|part| part.encode_utf16().count() > LONGEST_NAME);
    let is_unsafe =
        entry.unsafe_name || parts.is_empty() || !parts.iter().all(|part| is_plain(part));
    Planned {
        number,
        path: if is_unsafe {
            String::new()
        } else {
            parts.join("/")
        },
        size: entry.size,
        folder: entry.folder,
        problem: if entry.link {
            Some(Problem::Link)
        } else if is_unsafe {
            Some(Problem::UnsafeName)
        } else if entry.encrypted {
            Some(Problem::Password)
        } else if too_long {
            Some(Problem::TooLong)
        } else {
            None
        },
        name: entry.name,
    }
}

/// Windows does not tell `a.txt` from `A.TXT`, so neither does this, on any system.
fn mark_same_names(items: &mut [Planned]) {
    let mut files: HashMap<String, usize> = HashMap::new();
    let mut folders = HashSet::new();
    for item in items.iter().filter(|item| item.problem.is_none()) {
        let key = item.path.to_lowercase();
        for (end, _) in key.match_indices('/') {
            if !folders.contains(&key[..end]) {
                folders.insert(key[..end].to_owned());
            }
        }
        if item.folder {
            folders.insert(key);
        } else {
            *files.entry(key).or_default() += 1;
        }
    }
    for item in items.iter_mut().filter(|item| item.problem.is_none()) {
        let key = item.path.to_lowercase();
        // A folder may be listed twice; a file that is also a folder cannot be made.
        if !item.folder && (files[&key] > 1 || folders.contains(&key)) {
            item.problem = Some(Problem::SameName);
        }
    }
}

/// Looks at what is in the folder now. `unpack` looks again.
fn in_the_way(folder: &Path, item: &Planned) -> Option<Problem> {
    let mut path = folder.to_owned();
    let mut parts = item.path.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let last = parts.peek().is_none();
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            // Not true for links and junctions.
            Ok(found) if found.is_dir() && (!last || item.folder) => {}
            Ok(_) if last && !item.folder => return Some(Problem::Exists),
            _ => return Some(Problem::Blocked),
        }
    }
    None
}

/// Why a planned item was not written. Nothing of it is left behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Known from the plan, or found when it was written.
    Problem(Problem),
    /// The item is damaged or packed in a way that is not supported.
    Zip(Reason),
    /// The system refused, for example because of permissions.
    NotWritten,
    DiskFull,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnpackReport {
    /// The numbers of the items that were written completely.
    pub written: Vec<usize>,
    pub failed: Vec<(usize, Failure)>,
    /// Folders that were made, in that order, each as a path below the plan's folder. Empty text means that
    /// folder itself. For an undo.
    pub folders: Vec<String>,
    /// Files that could not get the internet mark of the ZIP.
    pub unmarked: u64,
    /// Why it ended before the last item. What is in `written` stays.
    pub stopped: Option<Reason>,
}

impl Plan {
    /// Whether `entries` is still the list that this plan was made from.
    pub fn fits(&self, entries: &[ZipEntry]) -> bool {
        self.items.iter().all(|item| {
            entries.get(item.number).is_some_and(|entry| {
                (&entry.name, entry.size, entry.folder, entry.link)
                    == (&item.name, item.size, item.folder, false)
                    || item.problem == Some(Problem::Link) && entry.link
            })
        })
    }
}

/// Writes the items of an approved plan. Never replaces, follows or runs anything.
///
/// `input` must be the same ZIP. `mark` is what [`Mark::of`] gives for it. `progress` gets the number of
/// bytes written so far. After a crash or a power cut, the file being written can be left incomplete.
pub fn unpack(
    mut input: impl Read + Seek,
    plan: &Plan,
    mark: Option<&Mark>,
    limits: &UnpackLimits,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<UnpackReport, Error> {
    let entries = list(&mut input, &limits.list, cancelled)?;
    if !plan.fits(&entries) {
        return Err(Error::Changed);
    }
    let whole = Limits {
        time: limits.time,
        ..limits.list.clone()
    };
    let guard = Guard::new(&whole, cancelled);
    let mut items = Items::open(input, &guard)?;

    let mut writer = Writer::begin(plan, mark)?;
    let result = items.walk(&entries, |number, _, packed| {
        match writer.start(number) {
            Start::Go => {}
            Start::Done => return Ok(Next::Go),
            Start::Stop => return Ok(Next::Stop),
        }
        let result = packed.unpack(&mut |piece| {
            writer.write(piece)?;
            progress(writer.bytes);
            Ok(())
        });
        match result {
            Ok(()) => writer.end(Ok(())),
            Err(Broken::Item(reason)) => writer.end(Err(Failure::Zip(reason))),
            Err(Broken::Write(failure)) => writer.end(Err(failure)),
            Err(Broken::File(reason)) => return Err(reason),
        }
        Ok(Next::Go)
    });
    Ok(writer.finish(result.err()))
}

/// Unpacks the items with these numbers and hands them to `sink`, for a [`Writer`] in another process.
/// Folders and links are left out. Fails before the first one if they hold more than `limits.bytes`.
pub fn stream(
    mut input: impl Read + Seek,
    numbers: &[usize],
    limits: &UnpackLimits,
    cancelled: &dyn Fn() -> bool,
    sink: &mut dyn FnMut(usize, Piece<'_>),
) -> Result<(), Reason> {
    let entries = list(&mut input, &limits.list, cancelled)?;
    let wanted: HashSet<usize> = numbers.iter().copied().collect();
    let wanted =
        |number: usize, entry: &ZipEntry| wanted.contains(&number) && !entry.folder && !entry.link;
    let size = entries
        .iter()
        .enumerate()
        .filter(|(number, entry)| wanted(*number, entry))
        .fold(0_u64, |sum, (_, entry)| sum.saturating_add(entry.size));
    if size > limits.bytes {
        return Err(Reason::TooLarge);
    }
    let whole = Limits {
        time: limits.time,
        ..limits.list.clone()
    };
    let guard = Guard::new(&whole, cancelled);
    Items::open(input, &guard)?.walk(&entries, |number, entry, packed| {
        if !wanted(number, entry) {
            return Ok(Next::Go);
        }
        let result = packed.unpack::<Infallible>(&mut |piece| {
            sink(number, Piece::Bytes(piece));
            Ok(())
        });
        match result {
            Ok(()) => sink(number, Piece::End(Ok(()))),
            Err(Broken::Item(reason)) => sink(number, Piece::End(Err(reason))),
            Err(Broken::File(reason)) => return Err(reason),
            Err(Broken::Write(never)) => match never {},
        }
        Ok(Next::Go)
    })
}

/// What [`stream`] hands over.
#[derive(Debug)]
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    /// After an error, what came of the item is worthless.
    End(Result<(), Reason>),
}

/// What to do after [`Writer::start`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Write its bytes, then end it.
    Go,
    /// Nothing more to do for this item: it is a folder, was left out, or is not in the plan.
    Done,
    /// The disk is full.
    Stop,
}

/// Puts the items of an approved plan on the disk. Never replaces, follows or runs anything. A file that was
/// not ended is removed again.
pub struct Writer<'a> {
    plan: &'a Plan,
    planned: HashMap<usize, &'a Planned>,
    mark: Option<&'a Mark>,
    report: UnpackReport,
    open: Option<Open>,
    bytes: u64,
}

struct Open {
    number: usize,
    path: PathBuf,
    file: File,
    left: u64,
}

impl<'a> Writer<'a> {
    /// Makes the folder if it is a new one. `mark` is what [`Mark::of`] gives for the ZIP.
    pub fn begin(plan: &'a Plan, mark: Option<&'a Mark>) -> Result<Self, Error> {
        let mut report = UnpackReport::default();
        if plan.new_folder {
            // Fails if something appeared there since.
            fs::create_dir(&plan.folder).map_err(|_| Error::Folder)?;
            report.folders.push(String::new());
        } else if !is_real_folder(&plan.folder) {
            return Err(Error::Folder);
        }
        Ok(Self {
            plan,
            planned: plan.items.iter().map(|item| (item.number, item)).collect(),
            mark,
            report,
            open: None,
            bytes: 0,
        })
    }

    /// Written so far, all items together.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn start(&mut self, number: usize) -> Start {
        self.drop_open();
        if self.is_full() {
            return Start::Stop;
        }
        let Some(&item) = self.planned.get(&number) else {
            return Start::Done;
        };
        let made = match item.problem {
            Some(problem) => Err(Failure::Problem(problem)),
            None => self.make(item),
        };
        match made {
            Ok(Some(open)) => {
                self.open = Some(open);
                Start::Go
            }
            Ok(None) => {
                self.report.written.push(number);
                Start::Done
            }
            Err(failure) => {
                self.report.failed.push((number, failure));
                if self.is_full() {
                    Start::Stop
                } else {
                    Start::Done
                }
            }
        }
    }

    /// The folders on the way, and the empty file unless the item is a folder itself.
    fn make(&mut self, item: &Planned) -> Result<Option<Open>, Failure> {
        let mut path = self.plan.folder.clone();
        let mut below = String::new();
        let mut parts = item.path.split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            if parts.peek().is_none() && !item.folder {
                break;
            }
            if !below.is_empty() {
                below.push('/');
            }
            below.push_str(part);
            match fs::create_dir(&path) {
                Ok(()) => self.report.folders.push(below.clone()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    if !is_real_folder(&path) {
                        return Err(Failure::Problem(Problem::Blocked));
                    }
                }
                Err(error) => return Err(failure(&error)),
            }
        }
        if item.folder {
            return Ok(None);
        }
        // Fails if anything has this name, also a link that leads nowhere.
        let file = File::create_new(&path).map_err(|error| failure(&error))?;
        // First, so that there is no moment in which the content is there without it.
        if self.mark.is_some_and(|mark| !mark.put(&path)) {
            self.report.unmarked += 1;
        }
        Ok(Some(Open {
            number: item.number,
            path,
            file,
            left: item.size,
        }))
    }

    /// Fails if the item holds more than the plan says, or cannot be written. Then end it with that failure.
    pub fn write(&mut self, piece: &[u8]) -> Result<(), Failure> {
        let open = self.open.as_mut().ok_or(Failure::NotWritten)?;
        let length = piece.len() as u64;
        open.left = open
            .left
            .checked_sub(length)
            .ok_or(Failure::Zip(Reason::Damaged))?;
        open.file
            .write_all(piece)
            .map_err(|error| failure(&error))?;
        self.bytes += length;
        Ok(())
    }

    /// Does nothing when no file was started.
    pub fn end(&mut self, result: Result<(), Failure>) {
        let Some(open) = &self.open else {
            return;
        };
        let number = open.number;
        let result = match result {
            Ok(()) if open.left > 0 => Err(Failure::Zip(Reason::Damaged)),
            other => other,
        };
        match result {
            Ok(()) => {
                self.open = None;
                self.report.written.push(number);
            }
            Err(failure) => {
                self.drop_open();
                self.report.failed.push((number, failure));
            }
        }
    }

    /// `stopped` says why it ended before the last item, if it did.
    pub fn finish(mut self, stopped: Option<Reason>) -> UnpackReport {
        self.drop_open();
        self.report.stopped = if self.is_full() {
            Some(Reason::TooLarge)
        } else {
            stopped
        };
        std::mem::take(&mut self.report)
    }

    fn is_full(&self) -> bool {
        self.report
            .failed
            .last()
            .is_some_and(|last| last.1 == Failure::DiskFull)
    }

    /// Removes the file that was made last, if it is incomplete.
    fn drop_open(&mut self) {
        if let Some(open) = self.open.take() {
            drop(open.file);
            let _ = fs::remove_file(&open.path);
        }
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        self.drop_open();
    }
}

fn failure(error: &io::Error) -> Failure {
    match error.kind() {
        ErrorKind::AlreadyExists => Failure::Problem(Problem::Exists),
        ErrorKind::InvalidFilename => Failure::Problem(Problem::TooLong),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Failure::DiskFull,
        _ => Failure::NotWritten,
    }
}

/// False for links and junctions, wherever they lead.
fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}
