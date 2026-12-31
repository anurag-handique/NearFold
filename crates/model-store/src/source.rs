//! Opens the user's file for reading only, and only if that is safe.

use crate::{Error, Result};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

/// Enough to notice that a file was replaced or written to since it was examined.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub size: u64,
    modified: Option<SystemTime>,
}

impl Version {
    pub fn of(file: &File) -> Result<Self> {
        let found = file.metadata().map_err(|_| Error::Unreadable)?;
        Ok(Self {
            size: found.len(),
            modified: found.modified().ok(),
        })
    }
}

pub fn open(path: &Path) -> Result<(File, Version)> {
    // First without opening it: opening a cloud-only file can start a download, and opening a pipe
    // can wait for ever.
    refuse_unsafe(&fs::symlink_metadata(path).map_err(explain)?)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        // For a file that is swapped for a link or a pipe between the two steps.
        options.custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
    }
    let file = options.open(path).map_err(explain)?;
    refuse_unsafe(&file.metadata().map_err(explain)?)?;
    let version = Version::of(&file)?;
    Ok((file, version))
}

fn refuse_unsafe(found: &Metadata) -> Result<()> {
    if found.is_symlink() {
        Err(Error::Link)
    } else if !found.is_file() {
        Err(Error::NotAFile)
    } else if is_cloud_only(found) {
        Err(Error::CloudOnly)
    } else {
        Ok(())
    }
}

fn explain(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::NotFound => Error::NotFound,
        _ => Error::Unreadable,
    }
}

#[cfg(windows)]
fn is_cloud_only(found: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    cloud_only(found.file_attributes())
}

/// The same attributes as `is_cloud_only` in `crates/core`: offline, recall on open and recall on data
/// access.
#[cfg(any(windows, test))]
fn cloud_only(attributes: u32) -> bool {
    attributes & (0x1000 | 0x0004_0000 | 0x0040_0000) != 0
}

/// Linux has no common mark for such files.
#[cfg(not(windows))]
fn is_cloud_only(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_only_attributes_are_recognised() {
        for attributes in [0x1020, 0x0004_0020, 0x0040_0020] {
            assert!(cloud_only(attributes));
        }
        assert!(!cloud_only(0x20)); // an ordinary file
        assert!(!cloud_only(0x8_0020)); // "always keep on this device"
    }
}
