//! Windows: one `ReadDirectoryChangesW` for a folder and everything below it.
#![allow(unsafe_code)]

use crate::{Ended, Ignore, Report};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, ERROR_NOTIFY_ENUM_DIR, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ACTION_MODIFIED, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetFileAttributesW,
    INVALID_FILE_ATTRIBUTES, ReadDirectoryChangesW,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};

/// From `WindowsProgramming`, which would need another feature of the package.
const DRIVE_FIXED: u32 = 3;
const DRIVE_RAMDISK: u32 = 6;

const CHANGES: u32 = FILE_NOTIFY_CHANGE_FILE_NAME
    | FILE_NOTIFY_CHANGE_DIR_NAME
    | FILE_NOTIFY_CHANGE_ATTRIBUTES
    | FILE_NOTIFY_CHANGE_SIZE
    | FILE_NOTIFY_CHANGE_LAST_WRITE
    | FILE_NOTIFY_CHANGE_CREATION;

struct Event(OwnedHandle);

impl Event {
    /// Stays set until it is used again.
    fn new() -> io::Result<Self> {
        // SAFETY: no name and no attributes are given, and the result is checked before it is owned.
        unsafe {
            let handle = CreateEventW(null(), 1, 0, null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(OwnedHandle::from_raw_handle(handle)))
        }
    }
}

struct Guard(Arc<Event>);

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: the event is open as long as `self.0` lives.
        unsafe { SetEvent(self.0.0.as_raw_handle()) };
    }
}

pub fn start(folder: &Path, ignore: &Ignore, report: Report) -> Box<dyn Send> {
    let Ok(stop) = Event::new().map(Arc::new) else {
        return Box::new(());
    };
    let guard = Guard(stop.clone());
    let (folder, ignore) = (folder.to_owned(), ignore.clone());
    // When no thread can be started, the report is dropped, which says so.
    let _ = std::thread::Builder::new()
        .name("watch".into())
        .spawn(move || {
            if let Err(why) = run(&folder, &ignore, &stop, &report) {
                report.ended(why);
            }
        });
    Box::new(guard)
}

fn run(top: &Path, ignore: &Ignore, stop: &Event, report: &Report) -> Result<(), Ended> {
    if !is_fixed(top) {
        return Err(Ended::NotSupported);
    }
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OVERLAPPED,
        )
        .open(top)
        .map_err(|_| Ended::Gone)?;
    let kind = folder.metadata().map_err(|_| Ended::Failed)?.file_type();
    if !kind.is_dir() {
        return Err(Ended::Gone);
    }
    let mut changes = Changes::new(folder).map_err(|_| Ended::Failed)?;
    let mut begun = false;
    loop {
        changes.ask()?;
        // Windows collects changes for this handle from the first request on, also between two requests.
        if !begun {
            begun = true;
            report.ready();
        }
        let Some(found) = changes.wait(stop)? else {
            return Ok(());
        };
        let counts = match found {
            Found::Lost => true,
            Found::Entries(entries) => entries.iter().any(|(action, name)| {
                let path = top.join(name);
                let kind = || is_folder(&path);
                // A folder "changes" when something in it does, which is reported by itself.
                !(ignore.covers(top, &path, kind)
                    || *action == FILE_ACTION_MODIFIED && kind() == Some(true))
            }),
        };
        if counts {
            report.changed();
        }
    }
}

enum Found {
    Entries(Vec<(u32, PathBuf)>),
    /// There were more changes than fit.
    Lost,
}

/// One request at a time. Windows writes to `buffer` and `state` while it runs, so both stay where they are
/// and are only given up after it has ended.
struct Changes {
    folder: File,
    done: Event,
    buffer: Box<[u32]>,
    state: Box<OVERLAPPED>,
    running: bool,
}

impl Changes {
    fn new(folder: File) -> io::Result<Self> {
        Ok(Self {
            folder,
            done: Event::new()?,
            buffer: vec![0; 16 << 10].into_boxed_slice(),
            state: Box::default(),
            running: false,
        })
    }

    fn ask(&mut self) -> Result<(), Ended> {
        *self.state = OVERLAPPED {
            hEvent: self.done.0.as_raw_handle(),
            ..OVERLAPPED::default()
        };
        // SAFETY: the folder was opened for overlapped use. No other request runs, and the buffer (aligned
        // to 4, as required) and the state live on the heap until this one has ended, see `Drop`.
        let ok = unsafe {
            ReadDirectoryChangesW(
                self.folder.as_raw_handle(),
                self.buffer.as_mut_ptr().cast(),
                size_of_val(&*self.buffer) as u32,
                1,
                CHANGES,
                null_mut(),
                &mut *self.state,
                None,
            )
        };
        if ok == 0 && io::Error::last_os_error().raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(Ended::Gone);
        }
        self.running = true;
        Ok(())
    }

    /// `None` when it should stop.
    fn wait(&mut self, stop: &Event) -> Result<Option<Found>, Ended> {
        let both = [stop.0.as_raw_handle(), self.done.0.as_raw_handle()];
        // SAFETY: both handles are open.
        let woken = unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE) };
        if woken == WAIT_OBJECT_0 {
            return Ok(None);
        }
        if woken != WAIT_OBJECT_0 + 1 {
            return Err(Ended::Failed);
        }
        match self.result() {
            Ok(0) => Ok(Some(Found::Lost)),
            Ok(length) => {
                let bytes: Vec<u8> = self
                    .buffer
                    .iter()
                    .flat_map(|part| part.to_ne_bytes())
                    .take(length)
                    .collect();
                Ok(Some(entries(&bytes).map_or(Found::Lost, Found::Entries)))
            }
            Err(error) if error.raw_os_error() == Some(ERROR_NOTIFY_ENUM_DIR as i32) => {
                Ok(Some(Found::Lost))
            }
            // The folder was deleted, or its drive went away.
            Err(_) => Err(Ended::Gone),
        }
    }

    /// Waits for the running request to end.
    fn result(&mut self) -> io::Result<usize> {
        let mut length = 0;
        // SAFETY: the state belongs to a request on this handle, and the length is writable.
        let ok = unsafe {
            GetOverlappedResult(self.folder.as_raw_handle(), &*self.state, &mut length, 1)
        };
        let error = io::Error::last_os_error();
        self.running = false;
        if ok == 0 {
            Err(error)
        } else {
            Ok(length as usize)
        }
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        if self.running {
            // SAFETY: the handle is open and the state belongs to its running request. When it has already
            // ended, this does nothing.
            unsafe { CancelIoEx(self.folder.as_raw_handle(), &*self.state) };
            let _ = self.result();
        }
    }
}

/// Reads a list of `FILE_NOTIFY_INFORMATION`. `None` when it is malformed.
fn entries(bytes: &[u8]) -> Option<Vec<(u32, PathBuf)>> {
    let number = |at: usize| {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_ne_bytes(four.try_into().ok()?))
    };
    let (mut found, mut at) = (Vec::new(), 0_usize);
    loop {
        let (next, action, length) = (number(at)?, number(at + 4)?, number(at + 8)? as usize);
        let name: Vec<u16> = bytes
            .get(at + 12..(at + 12).checked_add(length)?)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| u16::from_ne_bytes(*two))
            .collect();
        found.push((action, OsString::from_wide(&name).into()));
        if next == 0 {
            return Some(found);
        }
        at = at.checked_add(next as usize)?;
    }
}

/// `None` when nothing is there. Opens nothing, because even for a moment that could keep the person from
/// renaming a folder above it.
fn is_folder(path: &Path) -> Option<bool> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the text ends with zero.
    let attributes = unsafe { GetFileAttributesW(path.as_ptr()) };
    (attributes != INVALID_FILE_ATTRIBUTES).then_some(attributes & FILE_ATTRIBUTE_DIRECTORY != 0)
}

fn is_fixed(folder: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = format!("{}:\\", char::from(letter));
    let root: Vec<u16> = OsStr::new(&root).encode_wide().chain([0]).collect();
    // SAFETY: the text ends with zero.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    matches!(kind, DRIVE_FIXED | DRIVE_RAMDISK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_lists_are_not_trusted() {
        let entry = |next: u32, length: u32, name: &str| -> Vec<u8> {
            let mut bytes: Vec<u8> = [next, 1, length]
                .iter()
                .flat_map(|n| n.to_ne_bytes())
                .collect();
            bytes.extend(name.encode_utf16().flat_map(u16::to_ne_bytes));
            bytes
        };
        let two = [entry(16, 4, "ab"), entry(0, 2, "c")].concat();
        let names: Vec<PathBuf> = entries(&two)
            .unwrap()
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names, [PathBuf::from("ab"), PathBuf::from("c")]);
        assert!(entries(&entry(0, 400, "ab")).is_none());
        assert!(entries(&entry(400, 4, "ab")).is_none());
        assert!(entries(&entry(0, u32::MAX, "ab")).is_none());
        assert!(entries(&[0; 5]).is_none());
    }
}
