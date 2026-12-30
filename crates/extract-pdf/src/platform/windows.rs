//! Calls to Windows need unsafe code. It is kept to this file.
#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::ptr::null;
use std::time::Duration;
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode,
};
use windows_sys::Win32::System::ErrorReporting::WerAddExcludedApplication;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub fn hide_window(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Two layers. The error mode covers most crashes and passes on to programs started from here. The
/// exclusion covers the rest, such as a Rust program that runs out of memory. Windows stores it for
/// this user under the program's file name, so it also covers another program of the same name.
pub fn no_crash_reports(tesseract: Option<&Path>) -> io::Result<()> {
    // SAFETY: takes flags only.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    exclude(std::env::current_exe()?.file_name())?;
    if let Some(program) = tesseract {
        exclude(program.file_name())?;
    }
    Ok(())
}

fn exclude(name: Option<&OsStr>) -> io::Result<()> {
    let name = name.ok_or(io::ErrorKind::InvalidInput)?;
    let wide: Vec<u16> = name.encode_wide().chain([0]).collect();
    // SAFETY: `wide` ends with a zero and outlives the call. 0 means this user only.
    let result = unsafe { WerAddExcludedApplication(wide.as_ptr(), 0) };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(result));
    }
    Ok(())
}

/// The limits hold until this is dropped, which also ends the program.
pub struct Limits(#[allow(dead_code)] OwnedHandle);

/// Windows closes the handle when this process ends in any way, so the program ends with it.
pub fn confine(child: &Child, memory_bytes: u64, _time: Duration) -> io::Result<Limits> {
    // SAFETY: no attributes and no name; the handle is checked before use and then owned.
    let job = unsafe {
        let handle = CreateJobObjectW(null(), null());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(handle)
    };
    // SAFETY: a plain structure of numbers, for which zero means unset.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.ProcessMemoryLimit = usize::try_from(memory_bytes).unwrap_or(usize::MAX);
    // SAFETY: both handles are open, and the size is that of the structure passed.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) != 0
            && AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0
    };
    if ok {
        Ok(Limits(job))
    } else {
        Err(io::Error::last_os_error())
    }
}
