//! The folder:
//!
//! ```text
//! models/<checksum>/model.gguf    a copy that passed every check
//! models/<checksum>/record.json   its name, licence and so on
//! incoming/<number>/              an import that is running, or was cut off
//! store.lock                      held while something changes
//! ```
//!
//! An import is built in `incoming` and its folder is then renamed, which happens completely or not at
//! all. A removal goes the other way. Deleting is limited to the two file names above.

use crate::checksum::Calculator;
use crate::source::{self, Version};
use crate::{Checksum, ChecksumStatus, Error, Licence, Model, Result, gguf, record};
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MODEL: &str = "model.gguf";
const RECORD: &str = "record.json";
/// Left free after an import, because a full system disk makes a PC unusable.
pub const RESERVE: u64 = 1 << 30;
const CHUNK: usize = 1 << 20;
/// Written data goes to the disk this often, so that cancelling never waits for gigabytes.
const FLUSH_EVERY: u64 = 256 << 20;
/// More folders than this are not looked at.
const MAX_LISTED: usize = 10_000;

fn now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| u64::try_from(time.as_millis()).ok())
}

/// Disk space, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    /// The size of the model.
    pub model: u64,
    /// What stays free for everything else.
    pub reserve: u64,
    /// `None` if the system does not say, as for a network folder.
    pub free: Option<u64>,
}

impl Space {
    /// `None` when the free space is unknown.
    pub fn is_enough(&self) -> Option<bool> {
        Some(self.free? >= self.model.saturating_add(self.reserve))
    }
}

/// What to show the user before an import.
pub struct Preview {
    /// The name of the chosen file, without its folder.
    pub file_name: String,
    /// The name the file gives itself.
    pub title: Option<String>,
    pub size: u64,
    pub licence: Licence,
    /// The folder that will hold the copy, in a new folder named after the checksum.
    pub destination: PathBuf,
    pub space: Space,
    source: PathBuf,
    version: Version,
}

/// Leaves paths and names out.
impl fmt::Debug for Preview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Preview")
            .field("size", &self.size)
            .field("licence", &self.licence)
            .field("space", &self.space)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Copying,
    /// Reading the copy back.
    Checking,
}

/// `done` of `total` bytes in this phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub model: Model,
    /// The store already had this exact file, so nothing was added.
    pub already_there: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// In order of file name.
    pub models: Vec<Model>,
    /// Folders in which something was changed or deleted from outside. Importing the file again
    /// repairs them, and they can be removed.
    pub broken: Vec<Broken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken {
    pub id: Checksum,
    pub problem: Problem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The model file is missing, or is not an ordinary file.
    Missing,
    /// The model file does not have the size it had.
    WrongSize,
    /// The record beside the model is missing or damaged.
    Record,
}

/// Cheap to clone. Several can use the same folder, also in different programs.
#[derive(Clone)]
pub struct Store {
    /// The models folder as the user would write it. Windows adds `\\?\` to resolved paths.
    shown: PathBuf,
    models: PathBuf,
    incoming: PathBuf,
    lock: PathBuf,
}

impl fmt::Debug for Store {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Store")
    }
}

impl Store {
    /// `folder` must be a full path to a folder used for nothing else. It is created if it is missing.
    /// Deletes what an interrupted import or removal left behind.
    pub fn open(folder: &Path) -> Result<Self> {
        if !folder.is_absolute() {
            return Err(Error::StoreFailed);
        }
        fs::create_dir_all(folder).map_err(store_failed)?;
        let shown = folder.join("models");
        let folder = fs::canonicalize(folder).map_err(store_failed)?;
        let store = Self {
            shown,
            models: folder.join("models"),
            incoming: folder.join("incoming"),
            lock: folder.join("store.lock"),
        };
        for part in [&store.models, &store.incoming] {
            match fs::create_dir(part) {
                Err(error) if error.kind() != ErrorKind::AlreadyExists => {
                    return Err(store_failed(error));
                }
                _ => {}
            }
        }
        store.check_folders()?;
        match store.lock() {
            Ok(_lock) => store.clean_up(),
            // The leftovers may be an import that is still running.
            Err(Error::Busy) => {}
            Err(error) => return Err(error),
        }
        Ok(store)
    }

    /// Bytes free where the models are, or `None` if the system does not say.
    pub fn free_space(&self) -> Option<u64> {
        nearfold_hardware::disk(&self.models).free
    }

    /// Reads the start of the chosen file and compares its size with the free space. Changes nothing.
    pub fn examine(&self, file: &Path) -> Result<Preview> {
        let source = std::path::absolute(file).map_err(|_| Error::NotFound)?;
        let (mut file, version) = source::open(&source)?;
        let header = gguf::read(&mut file)?;
        let name = source.file_name().unwrap_or_default().to_string_lossy();
        Ok(Preview {
            file_name: gguf::clean(&name).unwrap_or_else(|| "unknown".to_owned()),
            title: header.title,
            size: version.size,
            licence: header.licence,
            destination: self.shown.clone(),
            space: self.space(version.size),
            source,
            version,
        })
    }

    /// Copies the examined file into the store. `expected` is the checksum its publisher gives, if the
    /// user has one. `cancelled` is asked about once for every megabyte.
    ///
    /// The model is in the store only when this returns `Ok`, except for [`Error::StoreFailed`]: if the
    /// system reports an error at the very last step, the complete and checked model can be there.
    pub fn import(
        &self,
        preview: &Preview,
        expected: Option<Checksum>,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Imported> {
        self.check_folders()?;
        let _lock = self.lock()?;
        self.clean_up();
        let (mut source, version) = source::open(&preview.source)?;
        if version != preview.version {
            return Err(Error::Changed);
        }
        if self.space(version.size).is_enough() == Some(false) {
            return Err(Error::NotEnoughSpace);
        }

        let staged = Staged::new(&self.incoming)?;
        let path = staged.folder.join(MODEL);
        let mut copy = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(store_failed)?;
        let id = copy_file(&mut source, &mut copy, version.size, cancelled, progress)?;
        if Version::of(&source)? != version {
            return Err(Error::Changed);
        }
        if expected.is_some_and(|expected| expected != id) {
            return Err(Error::ChecksumMismatch);
        }
        copy.rewind().map_err(store_failed)?;
        if checksum(&mut copy, version.size, cancelled, progress)? != Some(id) {
            return Err(Error::CopyDiffers);
        }
        // From the copy, so that it describes exactly the bytes that are kept.
        let header = gguf::read(&mut copy)?;
        if header.licence != preview.licence || header.title != preview.title {
            return Err(Error::Changed);
        }
        drop(copy);
        let model = Model {
            id,
            file_name: preview.file_name.clone(),
            title: header.title,
            size: version.size,
            licence: header.licence,
            expected_checksum: match expected {
                Some(_) => ChecksumStatus::Matched,
                None => ChecksumStatus::Unknown,
            },
            imported_at: now(),
        };
        self.place(staged, model, cancelled, progress)
    }

    /// Takes a file that Nearfold itself downloaded into its own folder, on the same disk as the
    /// store, so that it is moved and no second copy is needed. It is read and compared with
    /// `expected` first. A file that does not match is deleted. A cancelled check leaves it in place.
    pub fn adopt(
        &self,
        file: &Path,
        name: &str,
        expected: Checksum,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Imported> {
        self.check_folders()?;
        let _lock = self.lock()?;
        self.clean_up();
        let (mut source, version) = source::open(file)?;
        let found = checksum(&mut source, version.size, cancelled, progress)?;
        if found != Some(expected) {
            drop(source);
            fs::remove_file(file).map_err(store_failed)?;
            return Err(Error::ChecksumMismatch);
        }
        source.rewind().map_err(store_failed)?;
        let header = gguf::read(&mut source)?;
        if Version::of(&source)? != version {
            return Err(Error::Changed);
        }
        drop(source);
        let staged = Staged::new(&self.incoming)?;
        rename(file, &staged.folder.join(MODEL))?;
        let model = Model {
            id: expected,
            file_name: gguf::clean(name).unwrap_or_else(|| "unknown".to_owned()),
            title: header.title,
            size: version.size,
            licence: header.licence,
            expected_checksum: ChecksumStatus::Matched,
            imported_at: now(),
        };
        self.place(staged, model, cancelled, progress)
    }

    /// Puts a staged and checked model into the list.
    fn place(
        &self,
        staged: Staged,
        mut model: Model,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Imported> {
        let id = model.id;
        let matched = model.expected_checksum == ChecksumStatus::Matched;
        let place = self.folder_of(id);
        if fs::symlink_metadata(&place).is_ok() {
            if let Some(mut found) = self.intact(id, cancelled, progress)? {
                if matched && found.expected_checksum == ChecksumStatus::Unknown {
                    found.expected_checksum = ChecksumStatus::Matched;
                    write_record(&staged.folder, &found)?;
                    rename(&staged.folder.join(RECORD), &place.join(RECORD))?;
                }
                return Ok(Imported {
                    model: found,
                    already_there: true,
                });
            }
            if let Ok(old) = self.read(id) {
                // The checksum is the ID, so a match in the past is still a match.
                if old.expected_checksum == ChecksumStatus::Matched {
                    model.expected_checksum = ChecksumStatus::Matched;
                }
            }
        }
        write_record(&staged.folder, &model)?;
        sync_folder(&staged.folder)?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if fs::symlink_metadata(&place).is_ok() {
            self.take_out(id)?;
        }
        rename(&staged.folder, &place)?;
        sync_folder(&self.models)?;
        Ok(Imported {
            model,
            already_there: false,
        })
    }

    /// Reads the records and compares sizes. Use [`Self::verify`] to read a whole model.
    pub fn list(&self) -> Result<Listing> {
        self.check_folders()?;
        let mut listing = Listing::default();
        for entry in fs::read_dir(&self.models)
            .map_err(store_failed)?
            .take(MAX_LISTED)
        {
            let entry = entry.map_err(store_failed)?;
            // Anything with another name is not ours, and is left alone.
            let Some(id) = entry.file_name().to_str().and_then(id_of) else {
                continue;
            };
            match self.read(id) {
                Ok(model) => listing.models.push(model),
                Err(problem) => listing.broken.push(Broken { id, problem }),
            }
        }
        listing
            .models
            .sort_by(|a, b| (&a.file_name, a.id).cmp(&(&b.file_name, b.id)));
        listing.broken.sort_by_key(|broken| broken.id);
        Ok(listing)
    }

    /// The store's copy, for the program that runs the model. Compares only its size.
    pub fn path(&self, id: Checksum) -> Result<PathBuf> {
        self.check_folders()?;
        let folder = self.folder_of(id);
        fs::symlink_metadata(&folder).map_err(|_| Error::NoSuchModel)?;
        self.read(id).map_err(|_| Error::Damaged)?;
        Ok(folder.join(MODEL))
    }

    /// Reads a whole model again. `false` means that it is broken or has changed since the import.
    pub fn verify(
        &self,
        id: Checksum,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<bool> {
        self.check_folders()?;
        fs::symlink_metadata(self.folder_of(id)).map_err(|_| Error::NoSuchModel)?;
        Ok(self.intact(id, cancelled, progress)?.is_some())
    }

    /// Deletes the store's copy and its record. The original that it was copied from is not touched.
    pub fn remove(&self, id: Checksum) -> Result<()> {
        self.check_folders()?;
        let _lock = self.lock()?;
        self.take_out(id)?;
        sync_folder(&self.models)?;
        self.clean_up();
        Ok(())
    }

    fn folder_of(&self, id: Checksum) -> PathBuf {
        self.models.join(id.to_string())
    }

    fn space(&self, model: u64) -> Space {
        Space {
            model,
            reserve: RESERVE,
            free: nearfold_hardware::disk(&self.models).free,
        }
    }

    /// A link here would make the store write or delete somewhere else.
    fn check_folders(&self) -> Result<()> {
        [&self.models, &self.incoming]
            .into_iter()
            .all(|folder| is_real_folder(folder))
            .then_some(())
            .ok_or(Error::StoreFailed)
    }

    /// Released when the file is closed, also when the program is killed.
    fn lock(&self) -> Result<File> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock)
            .map_err(store_failed)?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(Error::Busy),
            Err(TryLockError::Error(_)) => Err(Error::StoreFailed),
        }
    }

    /// Call only with the lock. What cannot be deleted now is tried again next time.
    fn clean_up(&self) {
        for entry in fs::read_dir(&self.incoming).into_iter().flatten().flatten() {
            delete(&entry.path());
        }
    }

    /// Moves a model out of the list in one step. [`Self::clean_up`] deletes it.
    fn take_out(&self, id: Checksum) -> Result<()> {
        let folder = self.folder_of(id);
        let found = fs::symlink_metadata(&folder).map_err(|_| Error::NoSuchModel)?;
        if !found.is_dir() {
            return Err(Error::UnexpectedFiles);
        }
        for entry in fs::read_dir(&folder).map_err(store_failed)? {
            let entry = entry.map_err(store_failed)?;
            let ours = entry.file_name() == MODEL || entry.file_name() == RECORD;
            if !ours || entry.file_type().map_err(store_failed)?.is_dir() {
                return Err(Error::UnexpectedFiles);
            }
        }
        rename(&folder, &new_name(&self.incoming))
    }

    fn read(&self, id: Checksum) -> std::result::Result<Model, Problem> {
        let folder = self.folder_of(id);
        if !is_real_folder(&folder) {
            return Err(Problem::Missing);
        }
        let size = match fs::symlink_metadata(folder.join(MODEL)) {
            Ok(found) if found.is_file() => found.len(),
            _ => return Err(Problem::Missing),
        };
        let model = read_record(&folder.join(RECORD))
            .filter(|model| model.id == id)
            .ok_or(Problem::Record)?;
        if model.size != size {
            return Err(Problem::WrongSize);
        }
        Ok(model)
    }

    /// The model, if every byte is as it was imported.
    fn intact(
        &self,
        id: Checksum,
        cancelled: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Option<Model>> {
        let Ok(model) = self.read(id) else {
            return Ok(None);
        };
        let mut file = File::open(self.folder_of(id).join(MODEL)).map_err(store_failed)?;
        let same = checksum(&mut file, model.size, cancelled, progress)? == Some(id);
        Ok(same.then_some(model))
    }
}

/// Only the exact spelling that the store writes.
fn id_of(name: &str) -> Option<Checksum> {
    let id: Checksum = name.parse().ok()?;
    (id.to_string() == name).then_some(id)
}

fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

fn read_record(path: &Path) -> Option<Model> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(record::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > record::MAX_BYTES {
        return None;
    }
    let mut model: Model = serde_json::from_slice(&bytes).ok()?;
    // Someone may have edited it.
    let clean = |text: &mut Option<String>| *text = text.as_deref().and_then(gguf::clean);
    clean(&mut model.title);
    clean(&mut model.licence.id);
    clean(&mut model.licence.name);
    clean(&mut model.licence.link);
    model.file_name = gguf::clean(&model.file_name)?;
    Some(model)
}

fn write_record(folder: &Path, model: &Model) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(model).map_err(|_| Error::StoreFailed)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(RECORD))
        .map_err(store_failed)?;
    file.write_all(&bytes).map_err(store_failed)?;
    file.sync_all().map_err(store_failed)
}

/// Returns the checksum of what was written.
fn copy_file(
    source: &mut File,
    copy: &mut File,
    total: u64,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Progress),
) -> Result<Checksum> {
    let mut flushed = 0;
    let (checksum, done) = pass(
        source,
        total,
        Error::Unreadable,
        cancelled,
        &mut |bytes, done| {
            copy.write_all(bytes).map_err(store_failed)?;
            if done - flushed >= FLUSH_EVERY {
                copy.sync_data().map_err(store_failed)?;
                flushed = done;
            }
            progress(Progress {
                phase: Phase::Copying,
                done,
                total,
            });
            Ok(())
        },
    )?;
    if done != total {
        return Err(Error::Changed);
    }
    copy.sync_all().map_err(store_failed)?;
    Ok(checksum)
}

/// `None` if the file does not have the size `total`.
fn checksum(
    file: &mut File,
    total: u64,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Progress),
) -> Result<Option<Checksum>> {
    let (checksum, done) = pass(
        file,
        total,
        Error::StoreFailed,
        cancelled,
        &mut |_, done| {
            progress(Progress {
                phase: Phase::Checking,
                done,
                total,
            });
            Ok(())
        },
    )?;
    Ok((done == total).then_some(checksum))
}

/// Reads at most one byte more than `total`, because a file can grow while it is read.
fn pass(
    input: &mut File,
    total: u64,
    failure: Error,
    cancelled: &dyn Fn() -> bool,
    each: &mut dyn FnMut(&[u8], u64) -> Result<()>,
) -> Result<(Checksum, u64)> {
    let mut input = input.take(total.saturating_add(1));
    let mut calculator = Calculator::default();
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    loop {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let count = match input.read(&mut buffer) {
            Ok(0) => return Ok((calculator.finish(), done)),
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(failure),
        };
        done += count as u64;
        if done > total {
            return Ok((calculator.finish(), done));
        }
        calculator.add(&buffer[..count]);
        each(&buffer[..count], done)?;
    }
}

/// An import that is not finished. Deleted when dropped, unless it was renamed into its place.
struct Staged {
    folder: PathBuf,
}

impl Staged {
    fn new(incoming: &Path) -> Result<Self> {
        let folder = new_name(incoming);
        fs::create_dir(&folder).map_err(store_failed)?;
        Ok(Self { folder })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        delete(&self.folder);
    }
}

/// The lock keeps others out, so the first free number stays free.
fn new_name(incoming: &Path) -> PathBuf {
    (0_u64..)
        .map(|number| incoming.join(number.to_string()))
        .find(|path| fs::symlink_metadata(path).is_err())
        .expect("a folder cannot hold that many entries")
}

/// Deletes only the two files the store makes, then the folder if nothing else is in it.
fn delete(folder: &Path) {
    if is_real_folder(folder) {
        let _ = fs::remove_file(folder.join(MODEL));
        let _ = fs::remove_file(folder.join(RECORD));
        let _ = fs::remove_dir(folder);
    }
}

/// On Windows a virus scanner often holds a new file for a moment, and a running model for longer.
fn rename(from: &Path, to: &Path) -> Result<()> {
    let mut attempts = if cfg!(windows) { 20 } else { 1 };
    loop {
        attempts -= 1;
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if !is_in_use(&error) => return Err(store_failed(error)),
            Err(_) if attempts == 0 => return Err(Error::InUse),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

#[cfg(windows)]
fn is_in_use(error: &io::Error) -> bool {
    // Access denied, sharing violation, lock violation.
    matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(not(windows))]
fn is_in_use(error: &io::Error) -> bool {
    error.kind() == ErrorKind::ResourceBusy
}

/// Makes a rename survive a power cut. Windows offers this only for files.
fn sync_folder(folder: &Path) -> Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    File::open(folder)
        .and_then(|folder| folder.sync_all())
        .map_err(store_failed)
}

fn store_failed(error: io::Error) -> Error {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Error::NotEnoughSpace,
        _ => Error::StoreFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_must_cover_the_model_and_the_reserve() {
        let space = |model, free| Space {
            model,
            reserve: RESERVE,
            free,
        };
        assert_eq!(space(10, Some(RESERVE + 10)).is_enough(), Some(true));
        assert_eq!(space(10, Some(RESERVE + 9)).is_enough(), Some(false));
        assert_eq!(space(u64::MAX, Some(1 << 40)).is_enough(), Some(false));
        assert_eq!(space(10, None).is_enough(), None);
    }

    #[test]
    fn a_full_disk_is_reported_as_such() {
        assert_eq!(
            store_failed(ErrorKind::StorageFull.into()),
            Error::NotEnoughSpace
        );
        assert_eq!(
            store_failed(ErrorKind::PermissionDenied.into()),
            Error::StoreFailed
        );
    }

    #[test]
    fn only_the_exact_folder_names_are_models() {
        let id = "a".repeat(64);
        assert!(id_of(&id).is_some());
        for name in [
            id.to_uppercase(),
            format!("sha256:{id}"),
            format!("{id} "),
            "..".to_owned(),
        ] {
            assert!(id_of(&name).is_none());
        }
    }
}
