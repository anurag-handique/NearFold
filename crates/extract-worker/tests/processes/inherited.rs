//! An open file that the worker inherits from the app by accident.
#![allow(unsafe_code)] // Windows only.

use nearfold_extract_worker::platform::close_inherited_files;
use std::fs::File;
use std::{env, fs};

/// In the worker: whether the file was there at first, and is gone afterwards.
pub fn present_then_closed() -> bool {
    let this = env::current_exe().unwrap();
    let number = fs::read_to_string(this.with_file_name("number")).unwrap();
    let number = number.parse().unwrap();
    let before = is_open(number);
    close_inherited_files().unwrap();
    before && !is_open(number)
}

#[cfg(target_os = "linux")]
pub fn allow(file: &File) -> usize {
    use rustix::io::{FdFlags, fcntl_setfd};
    use std::os::fd::AsRawFd;
    fcntl_setfd(file, FdFlags::empty()).unwrap();
    file.as_raw_fd() as usize
}

#[cfg(target_os = "linux")]
fn is_open(number: usize) -> bool {
    fs::read_link(format!("/proc/self/fd/{number}")).is_ok()
}

#[cfg(windows)]
pub fn allow(file: &File) -> usize {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    let handle = file.as_raw_handle();
    // SAFETY: the handle is open.
    let ok = unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    assert_ne!(ok, 0);
    handle as usize
}

#[cfg(windows)]
fn is_open(number: usize) -> bool {
    use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE};
    let mut flags = 0;
    // SAFETY: fails without harm for a number that is not a handle.
    unsafe { GetHandleInformation(number as HANDLE, &raw mut flags) != 0 }
}
