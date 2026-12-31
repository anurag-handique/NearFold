//! Writing a file at a place that the person chose.

use crate::{Error, Result};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overwrite {
    /// A file that is there stays; the answer is `Error::Exists`.
    Refuse,
    /// The person was asked about this very file and said yes. The system's save dialog does ask.
    Replace,
}

/// Writes `path` as a whole or not at all: `write` fills a new file beside it, which takes the name only
/// when it is complete. `extension` is the ending the name must have, and `data_folder` is Nearfold's own
/// folder, where nothing may be saved.
pub fn save_file<T>(
    path: &Path,
    extension: &str,
    data_folder: &Path,
    overwrite: Overwrite,
    write: impl FnOnce(&mut File) -> Result<T>,
) -> Result<T> {
    check(path, extension, data_folder, overwrite)?;
    let (unfinished, mut file) = Unfinished::create(path)?;
    let written = write(&mut file)?;
    file.sync_all()?;
    // Closed before it gets its name.
    drop(file);
    match overwrite {
        Overwrite::Replace => fs::rename(&unfinished.path, path)?,
        Overwrite::Refuse => publish_new(&unfinished.path, path)?,
    }
    Ok(written)
}

fn check(path: &Path, extension: &str, data_folder: &Path, overwrite: Overwrite) -> Result<()> {
    if !path
        .extension()
        .is_some_and(|given| given.eq_ignore_ascii_case(extension))
    {
        return Err(Error::Refused("The file name has the wrong ending."));
    }
    let Some(parent) = path.parent().filter(|_| path.is_absolute()) else {
        return Err(Error::Refused("Choose a full path."));
    };
    let parent = fs::canonicalize(parent)?;
    // A data folder that is not there holds nothing.
    if fs::canonicalize(data_folder).is_ok_and(|data| parent.starts_with(data)) {
        return Err(Error::Refused(
            "Choose a place outside Nearfold's own folder.",
        ));
    }
    match fs::symlink_metadata(path) {
        Ok(found) if !found.is_file() => Err(Error::Refused(
            "That name belongs to a folder or a link. Choose another.",
        )),
        Ok(_) if overwrite == Overwrite::Refuse => Err(Error::Exists),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Gives the finished file its name, without replacing one that appeared meanwhile.
fn publish_new(from: &Path, to: &Path) -> Result<()> {
    let taken = |error: io::Error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            Error::Exists
        } else {
            Error::Write(error)
        }
    };
    // A hard link fails when the name is taken. A rename would replace the file.
    match fs::hard_link(from, to) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(Error::Exists),
        // Some drives, such as FAT and exFAT ones, have no hard links.
        Err(_) => {}
    }
    let mut source = File::open(from)?;
    let mut target = File::create_new(to).map_err(taken)?;
    let copied = io::copy(&mut source, &mut target).and_then(|_| target.sync_all());
    if let Err(error) = copied {
        drop(target);
        // Made just above, so it is ours to remove.
        let _ = fs::remove_file(to);
        return Err(error.into());
    }
    Ok(())
}

/// The new file beside the chosen one. It is removed when this goes, unless it was renamed.
struct Unfinished {
    path: PathBuf,
}

impl Unfinished {
    fn create(target: &Path) -> Result<(Self, File)> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            ".nearfold-{}-{}.part",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed)
        );
        let path = target.with_file_name(name);
        let file = File::create_new(&path)?;
        Ok((Self { path }, file))
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // After a rename there is nothing at this name, and that is fine.
        let _ = fs::remove_file(&self.path);
    }
}
