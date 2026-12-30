//! Temporary folders for Tesseract, deleted whatever happens to the programs that use them.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

const PREFIX: &str = "ocr-";
/// Longer than any document may take by default.
const OLD: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Scratch(PathBuf);

impl Scratch {
    /// Makes a new empty folder in `parent`, and clears away any left by a power cut.
    pub fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(parent)?;
        clear_old(parent);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{PREFIX}{}-{number}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        delete(&self.0);
    }
}

/// Tries for a moment, because Windows keeps a file until the last program lets go of it. What is
/// still there after that goes with [`clear_old`].
pub fn delete(folder: &Path) {
    for _ in 0..40 {
        match fs::remove_dir_all(folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                thread::sleep(Duration::from_millis(25));
            }
            _ => return,
        }
    }
}

fn clear_old(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(PREFIX);
        let is_old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|time| {
                SystemTime::now()
                    .duration_since(time)
                    .is_ok_and(|age| age > OLD)
            });
        if ours && is_old && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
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
        assert!(!path.exists());
    }
}
