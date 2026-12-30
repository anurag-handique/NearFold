//! Linux. Not yet compiled or run by us; see APP-04 in docs/FEATURES.md.

use super::{Listed, list_with_std};
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

pub fn raw_bytes(name: &OsStr) -> Vec<u8> {
    name.as_bytes().to_vec()
}

pub fn list_folder(path: &Path, visit: &mut dyn FnMut(Listed) -> bool) -> io::Result<()> {
    // It may have been swapped for a link since its parent was listed.
    if fs::symlink_metadata(path)?.is_symlink() {
        return Err(io::Error::other("the folder is now a link"));
    }
    list_with_std(path, visit)
}

pub fn attributes(_metadata: &Metadata) -> u32 {
    0
}

pub fn file_id(metadata: &Metadata) -> Option<Vec<u8>> {
    Some([metadata.dev().to_le_bytes(), metadata.ino().to_le_bytes()].concat())
}

pub fn is_hidden(name: &OsStr, _metadata: &Metadata) -> bool {
    name.as_bytes().starts_with(b".")
}

pub fn is_cloud_only(_attributes: u32) -> bool {
    false
}

pub fn is_cloud_only_folder(_attributes: u32) -> bool {
    false
}

/// The filesystem's UUID when the system lists one. Device numbers can change at every restart.
pub fn volume_id(path: &Path) -> io::Result<Option<String>> {
    let device = fs::metadata(path)?.dev();
    let Ok(disks) = fs::read_dir("/dev/disk/by-uuid") else {
        return Ok(None);
    };
    Ok(disks
        .flatten()
        .find(|disk| fs::metadata(disk.path()).is_ok_and(|found| found.rdev() == device))
        .map(|disk| disk.file_name().to_string_lossy().into_owned()))
}

pub fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn display_folder(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        return root.to_owned();
    }
    format!("{}/{relative}", root.trim_end_matches('/'))
}

pub fn compare_key(name: &str) -> String {
    name.to_owned()
}

/// The system itself, and the per-user folders that hold browser profiles and caches.
pub fn system_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = [
        "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/run", "/sbin", "/sys",
        "/tmp", "/usr", "/var", "/snap",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = std::env::var_os("HOME") {
        for name in [".cache", ".config", ".local", ".mozilla", "snap"] {
            folders.push(Path::new(&home).join(name));
        }
    }
    folders
}

pub const SYSTEM_FOLDER_NAMES: &[&str] = &["lost+found"];

pub fn is_in_use(_error: &io::Error) -> bool {
    false
}

pub fn create_private_folder(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}
