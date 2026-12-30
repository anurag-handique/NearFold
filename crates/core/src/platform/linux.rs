//! Linux. Not yet compiled or run by us; see APP-04 in docs/FEATURES.md.

use super::{Kind, Listed, OnDisk, list_with_std};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

/// A path as it was stored: text, plus the exact bytes when the text is not enough.
pub fn stored_path(text: &str, raw: Option<&[u8]>) -> PathBuf {
    match raw {
        Some(raw) => OsString::from_vec(raw.to_vec()).into(),
        None => text.into(),
    }
}

/// Linux lets a folder be moved while it is open, so the time between check and use stays a gap.
pub fn hold_folder(path: &Path) -> io::Result<(File, PathBuf)> {
    Ok((File::open(path)?, fs::canonicalize(path)?))
}

pub fn inspect(path: &Path) -> io::Result<OnDisk> {
    let metadata = fs::symlink_metadata(path)?;
    let folder = fs::canonicalize(path.parent().unwrap_or(Path::new("/")))?;
    Ok(OnDisk {
        path: folder.join(path.file_name().unwrap_or_default()),
        kind: if metadata.is_symlink() {
            Kind::Link
        } else if metadata.is_file() {
            Kind::File
        } else {
            Kind::Other
        },
        attributes: 0,
        executable: metadata.mode() & 0o111 != 0,
    })
}

pub fn is_plain(_path: &Path) -> bool {
    true
}

/// The list of refused types and the executable mark decide here.
pub fn would_run(_extension: &str) -> bool {
    false
}

pub fn has_no_app(_error: &io::Error) -> bool {
    false
}

pub fn open_with_usual_app(path: &Path) -> io::Result<()> {
    xdg_open(path)
}

/// Opens the folder. Selecting the file in it would need a D-Bus library.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    xdg_open(path.parent().unwrap_or(path))
}

/// The path is one argument of its own, and it is absolute, so it cannot be taken for an option.
fn xdg_open(path: &Path) -> io::Result<()> {
    let mut child = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn is_in_use(_error: &io::Error) -> bool {
    false
}

pub fn create_private_folder(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}
