//! Temporary folders for Tesseract, deleted whatever happens to the programs that use them.

use std::fs::{self, DirEntry, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const PREFIX: &str = "ocr-";
const LOCK: &str = "lock";
/// For folders without a lock. Longer than any document may take by default.
const OLD: Duration = Duration::from_secs(24 * 60 * 60);

/// A folder, and next to it an empty file that is locked for as long as this exists. The system lets go
/// of the lock when the process ends in any way, so a folder without its lock is a leftover.
pub struct Scratch {
    folder: PathBuf,
    _lock: File,
}

impl Scratch {
    /// Makes a new empty folder in `parent`, and clears away any that were left behind.
    pub fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(parent)?;
        clear_leftovers(parent);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = parent.join(format!("{PREFIX}{}-{number}", process::id()));
            let path = lock_of(&folder);
            let lock = match File::create_new(&path) {
                Ok(lock) => lock,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            };
            // Another process may have taken the new file for a leftover before it was locked. Some
            // network folders know no locks; there, only age tells.
            if matches!(lock.try_lock(), Err(TryLockError::WouldBlock)) || !path.exists() {
                continue;
            }
            match fs::create_dir(&folder) {
                Ok(()) => {
                    return Ok(Self {
                        folder,
                        _lock: lock,
                    });
                }
                Err(error) => {
                    let _ = fs::remove_file(&path);
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(error);
                    }
                }
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.folder
    }

    /// Makes sure that the folder exists.
    pub fn renew(&self) -> io::Result<()> {
        fs::create_dir_all(&self.folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // What cannot be deleted now is a leftover for the next document.
        if delete(&self.folder, Duration::from_secs(1)) {
            let _ = fs::remove_file(lock_of(&self.folder));
        }
    }
}

fn lock_of(folder: &Path) -> PathBuf {
    folder.with_extension(LOCK)
}

/// Keeps trying for `patience`, because Windows keeps a file until the last program lets go of it.
/// Returns whether the folder is gone.
pub fn delete(folder: &Path, patience: Duration) -> bool {
    let end = Instant::now() + patience;
    loop {
        match fs::remove_dir_all(folder) {
            Ok(()) => return true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            Err(_) if Instant::now() >= end => return false,
            Err(_) => thread::sleep(Duration::from_millis(25)),
        }
    }
}

/// Deletes the folders of processes that are gone, and their lock files.
fn clear_leftovers(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
            continue;
        }
        let path = entry.path();
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let is_lock = !is_folder && path.extension().is_some_and(|end| end == LOCK);
        if !is_folder && !is_lock {
            continue;
        }
        let folder = path.with_extension("");
        let lock = File::options().write(true).open(lock_of(&folder));
        let left_behind = match lock.as_ref().map(File::try_lock) {
            Ok(Ok(())) => true,
            Ok(Err(TryLockError::WouldBlock)) => false,
            _ => is_old(&entry),
        };
        // Once only: the next document tries again.
        if left_behind && delete(&folder, Duration::ZERO) {
            let _ = fs::remove_file(lock_of(&folder));
        }
    }
}

fn is_old(entry: &DirEntry) -> bool {
    entry
        .metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|time| {
            SystemTime::now()
                .duration_since(time)
                .is_ok_and(|age| age > OLD)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_old_folders_of_ours_are_cleared() {
        let parent = tempfile::tempdir().unwrap();
        let make = |name: &str, old: bool| {
            let path = parent.path().join(name);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("page"), "x").unwrap();
            // Windows cannot open a folder this way, so the ages are only set elsewhere.
            if old && cfg!(unix) {
                let time = SystemTime::now() - OLD * 2;
                fs::File::open(&path).unwrap().set_modified(time).unwrap();
            }
            path
        };
        let (old, new, other) = (
            make("ocr-1-0", true),
            make("ocr-1-1", false),
            make("notes", true),
        );
        let scratch = Scratch::new(parent.path()).unwrap();
        let path = scratch.path().to_owned();
        assert!(path.is_dir());
        assert_eq!(old.exists(), !cfg!(unix));
        assert!(new.exists() && other.exists());
        drop(scratch);
        assert!(!path.exists() && !lock_of(&path).exists());
    }

    #[test]
    fn a_folder_is_cleared_once_its_owner_is_gone() {
        let parent = tempfile::tempdir().unwrap();
        // The lock file stays when a process is killed, but it is no longer locked.
        let left = parent.path().join("ocr-1-0");
        fs::create_dir(&left).unwrap();
        fs::write(left.join("page"), "x").unwrap();
        fs::write(lock_of(&left), "").unwrap();
        fs::write(parent.path().join("ocr-1-1.lock"), "").unwrap();

        let first = Scratch::new(parent.path()).unwrap();
        assert!(!left.exists());
        // Its own folder and lock are all there is.
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 2);
        fs::write(first.path().join("page"), "x").unwrap();
        let second = Scratch::new(parent.path()).unwrap();
        assert!(first.path().join("page").exists());
        drop((first, second));
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_deleted_folder_can_be_made_again() {
        let parent = tempfile::tempdir().unwrap();
        let scratch = Scratch::new(parent.path()).unwrap();
        assert!(delete(scratch.path(), Duration::ZERO));
        scratch.renew().unwrap();
        assert!(scratch.path().is_dir());
    }
}
