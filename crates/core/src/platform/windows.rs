//! Windows: fast folder listing with file IDs, cloud-only attributes and volume identity.
#![allow(unsafe_code)]

use super::{Entry, Kind, Listed, list_with_std};
use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::mem::{offset_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES,
    ERROR_NOT_SUPPORTED,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY,
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, GetFileInformationByHandle,
    GetFileInformationByHandleEx,
};

/// Set in the tag of links that stand for another place: symbolic links, junctions, mount points.
/// Cloud placeholders and compressed files are reparse points too, but without this bit.
const NAME_SURROGATE: u32 = 0x2000_0000;
/// 1 January 1970 in the Windows count of 100 ns steps since 1601.
const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

pub fn raw_bytes(name: &OsStr) -> Vec<u8> {
    name.encode_wide().flat_map(u16::to_le_bytes).collect()
}

/// Opens the folder itself, never what a link points to, and never triggers a cloud download.
fn open_folder(path: &Path) -> io::Result<File> {
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(path)?;
    // It may have been swapped for a link since its parent was listed.
    if folder.metadata()?.file_type().is_symlink() {
        return Err(io::Error::other("the folder is now a link"));
    }
    Ok(folder)
}

/// Lists a folder with one call for each 64 KiB of entries. No file is opened.
pub fn list_folder(path: &Path, visit: &mut dyn FnMut(Listed) -> bool) -> io::Result<()> {
    let folder = open_folder(path)?;
    let mut buffer = vec![0_u64; 8192];
    let bytes = buffer.len() * size_of::<u64>();
    let mut first = true;
    loop {
        let class = if first {
            FileIdBothDirectoryRestartInfo
        } else {
            FileIdBothDirectoryInfo
        };
        // SAFETY: the handle is open, and the buffer is writable for `bytes` bytes and aligned to 8,
        // as FILE_ID_BOTH_DIR_INFO requires.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                folder.as_raw_handle(),
                class,
                buffer.as_mut_ptr().cast(),
                bytes as u32,
            )
        };
        if ok == 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error().unwrap_or(0) as u32 {
                ERROR_NO_MORE_FILES => Ok(()),
                ERROR_FILE_NOT_FOUND if first => Ok(()),
                // Some network and removable drives do not offer this call.
                ERROR_INVALID_PARAMETER | ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED if first => {
                    list_with_std(path, visit)
                }
                _ => Err(error),
            };
        }
        first = false;

        let mut offset = 0_usize;
        loop {
            let name_at = offset + offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
            if name_at > bytes || offset + size_of::<FILE_ID_BOTH_DIR_INFO>() > bytes {
                return Err(io::Error::other("the drive returned a malformed list"));
            }
            // SAFETY: the check above keeps the fixed-size part inside the buffer, and every bit
            // pattern is valid for this plain structure.
            let info = unsafe {
                buffer
                    .as_ptr()
                    .cast::<u8>()
                    .add(offset)
                    .cast::<FILE_ID_BOTH_DIR_INFO>()
                    .read_unaligned()
            };
            let length = info.FileNameLength as usize / 2;
            if name_at + length * 2 > bytes {
                return Err(io::Error::other("the drive returned a malformed list"));
            }
            let mut wide = vec![0_u16; length];
            // SAFETY: the check above keeps the name inside the buffer, and `wide` has room for it.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    buffer.as_ptr().cast::<u8>().add(name_at),
                    wide.as_mut_ptr().cast::<u8>(),
                    length * 2,
                );
            }
            let name = OsString::from_wide(&wide);
            if name != "." && name != ".." && !visit(Listed::Entry(entry(name, &info))) {
                return Ok(());
            }
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
    }
}

fn entry(name: OsString, info: &FILE_ID_BOTH_DIR_INFO) -> Entry {
    let attributes = info.FileAttributes;
    // For reparse points, this field holds the tag.
    let is_link =
        attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && info.EaSize & NAME_SURROGATE != 0;
    Entry {
        name,
        kind: if is_link {
            Kind::Link
        } else if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            Kind::Folder
        } else {
            Kind::File
        },
        size: info.EndOfFile.max(0),
        modified_ns: ticks_to_ns(info.LastWriteTime),
        created_ns: ticks_to_ns(info.CreationTime),
        attributes,
        file_id: (info.FileId != 0 && info.FileId != -1)
            .then(|| info.FileId.to_le_bytes().to_vec()),
        hidden: attributes & FILE_ATTRIBUTE_HIDDEN != 0,
    }
}

fn ticks_to_ns(ticks: i64) -> Option<i64> {
    if ticks <= 0 {
        return None;
    }
    (ticks - UNIX_EPOCH_TICKS).checked_mul(100)
}

pub fn attributes(metadata: &Metadata) -> u32 {
    metadata.file_attributes()
}

/// The standard library cannot give this without opening the file, so it stays unknown.
pub fn file_id(_metadata: &Metadata) -> Option<Vec<u8>> {
    None
}

pub fn is_hidden(_name: &OsStr, metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

/// The contents are not on this PC, so reading them would download them.
pub fn is_cloud_only(attributes: u32) -> bool {
    attributes
        & (FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_OFFLINE)
        != 0
}

/// Listing this folder would ask the cloud service for its contents.
pub fn is_cloud_only_folder(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
}

/// Identifies the drive that holds `path`, to notice a different disk under the same letter.
pub fn volume_id(path: &Path) -> io::Result<Option<String>> {
    let folder = open_folder(path)?;
    // SAFETY: the structure is plain data, and the handle is open while the call fills it in.
    let info = unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = zeroed();
        if GetFileInformationByHandle(folder.as_raw_handle(), &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        info
    };
    Ok(Some(format!("{:08x}", info.dwVolumeSerialNumber)))
}

/// Removes the `\\?\` prefix that Windows adds to resolved paths.
pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
    }
}

/// Joins a stored relative path ('/' between names) to its root for display.
pub fn display_folder(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        return root.to_owned();
    }
    format!(
        r"{}\{}",
        root.trim_end_matches('\\'),
        relative.replace('/', r"\")
    )
}

/// Windows treats names that differ only in case as the same.
pub fn compare_key(name: &str) -> String {
    name.to_lowercase()
}

/// Windows, installed programs, and the per-user folder that holds browser profiles and caches.
pub fn system_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "LOCALAPPDATA",
        "APPDATA",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect();
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        folders.push(Path::new(&profile).join("AppData"));
    }
    folders
}

pub const SYSTEM_FOLDER_NAMES: &[&str] = &[
    "$Recycle.Bin",
    "System Volume Information",
    "$WinREAgent",
    "Recovery",
    "Config.Msi",
];

pub fn is_in_use(error: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION
    matches!(error.raw_os_error(), Some(32 | 33))
}

/// The per-user application data folder already belongs to this account only.
pub fn create_private_folder(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_only_is_read_from_the_attributes() {
        const ARCHIVE: u32 = 0x20;
        assert!(!is_cloud_only(ARCHIVE));
        assert!(is_cloud_only(ARCHIVE | 0x0040_0000)); // recall on data access
        assert!(is_cloud_only(ARCHIVE | 0x0004_0000)); // recall on open
        assert!(is_cloud_only(ARCHIVE | 0x1000)); // offline
        assert!(is_cloud_only_folder(0x10 | 0x0040_0000));
        assert!(!is_cloud_only_folder(0x10 | 0x1000));
    }

    #[test]
    fn only_links_that_stand_for_another_place_count_as_links() {
        let kind = |attributes, tag| {
            // SAFETY: plain data; all zeroes is a valid value.
            let mut info: FILE_ID_BOTH_DIR_INFO = unsafe { zeroed() };
            info.FileAttributes = attributes;
            info.EaSize = tag;
            entry(OsString::from("x"), &info).kind
        };
        assert_eq!(kind(0x410, 0xA000_0003), Kind::Link); // junction
        assert_eq!(kind(0x400, 0xA000_000C), Kind::Link); // symbolic link
        assert_eq!(kind(0x400, 0x9000_601A), Kind::File); // OneDrive file
        assert_eq!(kind(0x410, 0x9000_601A), Kind::Folder); // OneDrive folder
        assert_eq!(kind(0x20, 0xA000_0003), Kind::File); // not a reparse point at all
    }

    #[test]
    fn times_convert_and_paths_display_plainly() {
        assert_eq!(ticks_to_ns(UNIX_EPOCH_TICKS), Some(0));
        assert_eq!(ticks_to_ns(UNIX_EPOCH_TICKS + 1), Some(100));
        assert_eq!(ticks_to_ns(0), None);
        assert_eq!(ticks_to_ns(i64::MAX), None);
        assert_eq!(display_path(Path::new(r"\\?\C:\Docs")), r"C:\Docs");
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\nas\share")),
            r"\\nas\share"
        );
        assert_eq!(display_folder(r"C:\", "a/b"), r"C:\a\b");
        assert_eq!(display_folder(r"C:\Docs", ""), r"C:\Docs");
    }
}
