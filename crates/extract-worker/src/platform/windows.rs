//! Calls to Windows need unsafe code. It is kept to this file.
#![allow(unsafe_code)]

use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::zeroed;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_GENERIC_READ, FILE_TYPE_DISK,
    GetFileInformationByHandle, GetFileType,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::ErrorReporting::WerAddExcludedApplication;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess};

pub fn hide_window(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Rust opens files so that other programs do not inherit them, but a library in the app may not.
/// Windows has no list of them, so every handle number that a new process can have is tried. Folders
/// are left alone, because Windows itself may hold the current one this way.
pub fn close_inherited_files() -> io::Result<()> {
    const LAST: usize = 0x1_0000;
    let standard = [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ];
    for number in (4..LAST).step_by(4) {
        let handle = number as HANDLE;
        if standard.contains(&handle) {
            continue;
        }
        let mut flags = 0;
        // SAFETY: these fail without harm for a number that is not a handle. A handle that carries the
        // flag was inherited: this process has made none itself yet, so nothing here owns it.
        unsafe {
            if GetHandleInformation(handle, &raw mut flags) == 0
                || flags & HANDLE_FLAG_INHERIT == 0
                || GetFileType(handle) != FILE_TYPE_DISK
            {
                continue;
            }
            let mut about: BY_HANDLE_FILE_INFORMATION = zeroed();
            let folder = GetFileInformationByHandle(handle, &raw mut about) != 0
                && about.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
            if !folder && CloseHandle(handle) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

/// [`Pipe::send_file`] takes the right to write away.
pub fn read_only(file: &File) -> io::Result<File> {
    file.try_clone()
}

/// Two layers. The error mode covers most crashes and passes on to programs started from here. The
/// exclusion covers the rest, such as a Rust program that runs out of memory. Windows stores it for
/// this user under the program's file name. The PDF reader does both for itself and for Tesseract.
pub fn no_crash_reports() -> io::Result<()> {
    // SAFETY: takes flags only.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    let program = std::env::current_exe()?;
    let name = program.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let wide: Vec<u16> = name.encode_wide().chain([0]).collect();
    // SAFETY: `wide` ends with a zero and outlives the call. 0 means this user only.
    let result = unsafe { WerAddExcludedApplication(wide.as_ptr(), 0) };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

pub struct Pipe(ChildStdin);

pub fn start(command: &mut Command) -> io::Result<(Child, Pipe)> {
    let mut child = command.stdin(Stdio::piped()).spawn()?;
    match child.stdin.take() {
        Some(stdin) => Ok((child, Pipe(stdin))),
        None => {
            let _ = child.kill();
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
}

impl Pipe {
    pub fn send(&mut self, line: &[u8]) -> io::Result<()> {
        self.0.write_all(line)
    }

    /// Opens the file a second time inside the worker, for reading only, and tells it the handle.
    pub fn send_file(
        &mut self,
        worker: &Child,
        file: &File,
        line: impl FnOnce(u64) -> io::Result<Vec<u8>>,
    ) -> io::Result<()> {
        let mut theirs: HANDLE = null_mut();
        // SAFETY: all handles are open and `theirs` outlives the call. The new handle belongs to the
        // worker, which closes it, at the latest when it ends. It is not inherited by other programs.
        let ok = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                file.as_raw_handle(),
                worker.as_raw_handle(),
                &raw mut theirs,
                FILE_GENERIC_READ,
                0,
                0,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        self.0.write_all(&line(theirs as usize as u64)?)
    }
}

pub struct Input;

#[allow(clippy::new_without_default)]
impl Input {
    pub fn new() -> Self {
        Self
    }

    pub fn take_file(&mut self, number: u64) -> Option<File> {
        let handle = usize::try_from(number).ok().filter(|&number| number != 0)?;
        // SAFETY: the app made this handle for this process just before it sent the number, and sends
        // each number once, so nothing else owns it.
        Some(unsafe { File::from_raw_handle(handle as RawHandle) })
    }
}

impl Read for Input {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        io::stdin().read(buffer)
    }
}
