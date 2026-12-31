//! Everything that differs between operating systems. Only `open_to_read` can reach a file's contents.

#[cfg(unix)]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use linux::*;
#[cfg(windows)]
pub use windows::*;

use std::ffi::{OsStr, OsString};
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

/// A name as shown to people, plus the exact original when it is not valid Unicode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name {
    pub text: String,
    pub raw: Option<Vec<u8>>,
}

impl Name {
    pub fn new(name: &OsStr) -> Self {
        match name.to_str() {
            Some(text) => Self {
                text: text.to_owned(),
                raw: None,
            },
            None => Self {
                text: name.to_string_lossy().into_owned(),
                raw: Some(raw_bytes(name)),
            },
        }
    }

    /// The path of `child` inside this folder. '/' separates names on every system.
    pub fn join(&self, child: &Name) -> Name {
        if self.text.is_empty() {
            return child.clone();
        }
        let raw = (self.raw.is_some() || child.raw.is_some()).then(|| {
            let bytes = |name: &Name| match &name.raw {
                Some(raw) => raw.clone(),
                None => raw_bytes(OsStr::new(&name.text)),
            };
            [bytes(self), raw_bytes(OsStr::new("/")), bytes(child)].concat()
        });
        Name {
            text: format!("{}/{}", self.text, child.text),
            raw,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    /// A symbolic link or junction. Never followed.
    Link,
    /// A device, socket or pipe.
    Other,
}

#[derive(Debug)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    pub size: i64,
    pub modified_ns: Option<i64>,
    pub created_ns: Option<i64>,
    pub attributes: u32,
    pub file_id: Option<Vec<u8>>,
    pub hidden: bool,
}

pub enum Listed {
    Entry(Entry),
    /// One entry that could not be read. The rest of the folder still can be.
    Failed(OsString, io::Error),
}

/// What is really at a path, found without following a link and without reading the file.
pub struct OnDisk {
    pub path: std::path::PathBuf,
    pub kind: Kind,
    pub attributes: u32,
    /// Marked as a program, on systems that have such a mark.
    pub executable: bool,
}

/// What the system says about an open file, asked through the same handle that reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub kind: Kind,
    pub size: i64,
    pub modified_ns: Option<i64>,
    pub file_id: Option<Vec<u8>>,
    pub attributes: u32,
}

/// Lists a folder with the standard library: Linux, and drives without the faster Windows call.
fn list_with_std(path: &std::path::Path, visit: &mut dyn FnMut(Listed) -> bool) -> io::Result<()> {
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        // Does not follow links, and on Windows does not open the file.
        let listed = match entry.metadata() {
            Ok(metadata) => {
                let kind = metadata.file_type();
                Listed::Entry(Entry {
                    kind: if kind.is_symlink() {
                        Kind::Link
                    } else if kind.is_dir() {
                        Kind::Folder
                    } else if kind.is_file() {
                        Kind::File
                    } else {
                        Kind::Other
                    },
                    size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                    modified_ns: metadata.modified().ok().and_then(to_ns),
                    created_ns: metadata.created().ok().and_then(to_ns),
                    attributes: attributes(&metadata),
                    file_id: file_id(&metadata),
                    hidden: is_hidden(&entry.file_name(), &metadata),
                    name: entry.file_name(),
                })
            }
            Err(error) => Listed::Failed(entry.file_name(), error),
        };
        if !visit(listed) {
            break;
        }
    }
    Ok(())
}

pub fn to_ns(time: SystemTime) -> Option<i64> {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).ok(),
        Err(before) => i64::try_from(before.duration().as_nanos())
            .ok()
            .map(|ns| -ns),
    }
}

pub fn now_ns() -> i64 {
    to_ns(SystemTime::now()).unwrap_or(0)
}
