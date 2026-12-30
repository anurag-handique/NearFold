//! Windows. Asks the system through calls that any user may make, and reads one registry value.
#![allow(unsafe_code)]

use crate::{Disk, Graphics, Memory, Processor, clean_name, vendor_name};
use std::path::{Component, Path, Prefix};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND,
    IDXGIFactory1,
};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
use windows::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GlobalMemoryStatusEx, MEMORYSTATUSEX, RelationProcessorCore,
};
use windows::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount};
use windows::core::{HSTRING, PCWSTR, w};

/// What GetDriveTypeW answers, from its documentation.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

pub fn memory() -> Memory {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is writable and gives its own size, as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return Memory::default();
    }
    Memory {
        total: Some(status.ullTotalPhys),
        available: Some(status.ullAvailPhys),
    }
}

pub fn processor() -> Processor {
    // SAFETY: takes a number and returns a number; zero means it failed.
    let threads = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
    Processor {
        name: processor_name(),
        cores: cores(),
        threads: (threads > 0).then_some(threads as usize),
    }
}

fn processor_name() -> Option<String> {
    let mut buffer = [0_u16; 256];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: the buffer is writable for the length given, and only text is accepted.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    result.is_ok().then(|| clean_name(&text(&buffer)))?
}

fn cores() -> Option<usize> {
    let mut bytes = 0;
    // SAFETY: without a buffer, the call only writes the length it needs.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut bytes) };
    let mut buffer = vec![0_u64; (bytes as usize).div_ceil(8)];
    if buffer.is_empty() {
        return None;
    }
    // SAFETY: the buffer is writable for `bytes` bytes and aligned to 8, as the records require.
    unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buffer.as_mut_ptr().cast()),
            &mut bytes,
        )
    }
    .ok()?;
    count_records(buffer.get(..bytes as usize / 8)?)
}

/// Windows writes one record for each core. A record starts with its kind and then its length in
/// bytes, both of 32 bits, so the length is the upper half of the first 64.
fn count_records(buffer: &[u64]) -> Option<usize> {
    let mut rest = buffer;
    let mut count = 0;
    while let Some(first) = rest.first() {
        let length = (first >> 32) as usize;
        if length == 0 || !length.is_multiple_of(8) {
            return None;
        }
        rest = rest.get(length / 8..)?;
        count += 1;
    }
    (count > 0).then_some(count)
}

pub fn graphics() -> Option<Vec<Graphics>> {
    // SAFETY: no arguments. The objects are released when they are dropped.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut found = Vec::new();
    for index in 0.. {
        // SAFETY: the factory is valid, and any index may be asked for.
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(_) => return None,
        };
        // SAFETY: the adapter is valid.
        let info = unsafe { adapter.GetDesc1() }.ok()?;
        found.extend(describe(&info));
    }
    Some(found)
}

/// Leaves out the renderer that Windows runs on the processor. The structure also holds an ID for the
/// adapter, which is not passed on.
fn describe(info: &DXGI_ADAPTER_DESC1) -> Option<Graphics> {
    if info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
        return None;
    }
    Some(Graphics {
        name: clean_name(&text(&info.Description)),
        vendor: vendor_name(info.VendorId),
        dedicated_memory: Some(info.DedicatedVideoMemory as u64),
    })
}

pub fn disk(folder: &Path) -> Disk {
    // Without this, Windows may show a message box about an empty card reader.
    let mut before = THREAD_ERROR_MODE::default();
    // SAFETY: changes this thread only, and is undone below.
    let changed = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut before)) }.is_ok();
    let space = space(folder).unwrap_or_default();
    if changed {
        // SAFETY: see above.
        let _ = unsafe { SetThreadErrorMode(before, None) };
    }
    space
}

fn space(folder: &Path) -> Option<Disk> {
    if !is_local(folder) {
        return None;
    }
    // Resolves links, and can lead to a network folder. Only then does Windows look there, and its
    // free space is still not asked for.
    let folder = std::fs::canonicalize(folder).ok()?;
    if !is_local(&folder) {
        return None;
    }
    let (mut free, mut total) = (0, 0);
    // SAFETY: the path ends with zero, and both numbers are writable.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(folder.as_os_str()),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some(Disk {
        total: Some(total),
        free: Some(free),
    })
}

/// Whether the path starts with the letter of a drive in this PC. Does not contact a server.
fn is_local(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: the text ends with zero and outlives the call.
    let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    matches!(
        kind,
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK
    )
}

/// The text before the first zero.
fn text(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_are_counted_by_record_and_a_bad_list_is_unknown() {
        let record = |bytes: u64| bytes << 32;
        assert_eq!(count_records(&[record(16), 7, record(8)]), Some(2));
        assert_eq!(count_records(&[]), None);
        assert_eq!(count_records(&[record(0)]), None);
        assert_eq!(count_records(&[record(12), 0]), None);
        assert_eq!(count_records(&[record(24), 0]), None);
    }

    #[test]
    fn the_software_renderer_is_not_a_graphics_card() {
        let mut info = DXGI_ADAPTER_DESC1 {
            VendorId: 0x10de,
            DedicatedVideoMemory: 4 << 30,
            ..Default::default()
        };
        for (to, from) in info
            .Description
            .iter_mut()
            .zip("NVIDIA Quadro P620".encode_utf16())
        {
            *to = from;
        }
        assert_eq!(
            describe(&info),
            Some(Graphics {
                name: Some("NVIDIA Quadro P620".into()),
                vendor: Some("NVIDIA"),
                dedicated_memory: Some(4 << 30),
            })
        );
        info.Flags = DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32;
        assert_eq!(describe(&info), None);
    }

    #[test]
    fn this_pc_answers() {
        assert!(processor().name.is_some());
        // The list may be empty, but every Windows desktop can give one.
        assert!(graphics().is_some());
    }

    #[test]
    fn only_drives_in_this_pc_are_local() {
        assert!(is_local(&std::env::temp_dir()));
        assert!(!is_local(Path::new(r"\\server\share\models")));
        assert!(!is_local(Path::new(r"\\?\UNC\server\share")));
        assert!(!is_local(Path::new(r"\\.\PhysicalDrive0")));
    }
}
