//! Windows: fast folder listing with file IDs, cloud-only attributes and volume identity.
#![allow(unsafe_code)]

use super::{Entry, Facts, Kind, Listed, OnDisk, list_with_std};
use crate::scanner::{Mode, Surroundings};
use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::mem::{offset_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER,
    ERROR_NO_ASSOCIATION, ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_SEQUENTIAL_SCAN,
    FILE_GENERIC_READ, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
    FILE_RENAME_INFO, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo,
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, FileRenameInfo, GetDiskFreeSpaceExW,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    SetFileInformationByHandle,
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR, ASSOCSTR_COMMAND, ASSOCSTR_EXECUTABLE, AssocIsDangerous,
    AssocQueryStringW, ILFree, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NONE, NIIF_NOSOUND,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONHIDE,
    NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    IDI_APPLICATION, LoadIconW, MSG, PostQuitMessage, RegisterClassW, SW_SHOWNORMAL, SetTimer,
    WM_APP, WM_TIMER, WNDCLASSW,
};
use windows_sys::core::PCWSTR;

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
pub const CLOUD_ONLY: u32 =
    FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_OFFLINE;

pub fn is_cloud_only(attributes: u32) -> bool {
    attributes & CLOUD_ONLY != 0
}

/// Listing this folder would ask the cloud service for its contents.
pub fn is_cloud_only_folder(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0
}

fn handle_information(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    // SAFETY: the structure is plain data, and the handle is open while the call fills it in.
    unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = zeroed();
        if GetFileInformationByHandle(file.as_raw_handle(), &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(info)
    }
}

/// Opens a file for reading only. Also gives its true path. Other programs can still read, change,
/// rename and delete it meanwhile. Does not follow a link and does not make the cloud send the file; the
/// caller must look at the facts before reading.
pub fn open_to_read(path: &Path) -> io::Result<(File, PathBuf)> {
    let open = |flags| {
        OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN | FILE_FLAG_OPEN_NO_RECALL | flags)
            .open(path)
    };
    let file = open(FILE_FLAG_OPEN_REPARSE_POINT)?;
    let info = handle_information(&file)?;
    let real = final_path(&file)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0
        || is_cloud_only(info.dwFileAttributes)
        || file.metadata()?.file_type().is_symlink()
    {
        return Ok((file, real));
    }
    // Stored in a special way, such as deduplicated by Windows. Opened like this it would give the raw
    // stored form, so it is opened again in the usual way, and must still be the same file.
    let usual = open(0)?;
    let again = handle_information(&usual)?;
    let id = |info: &BY_HANDLE_FILE_INFORMATION| {
        (
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        )
    };
    if id(&again) != id(&info) || final_path(&usual)? != real {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    Ok((usual, real))
}

pub fn facts(file: &File) -> io::Result<Facts> {
    let info = handle_information(file)?;
    let join = |high: u32, low: u32| (i64::from(high) << 32) | i64::from(low);
    let id = join(info.nFileIndexHigh, info.nFileIndexLow);
    let modified = info.ftLastWriteTime;
    Ok(Facts {
        kind: if file.metadata()?.file_type().is_symlink() {
            Kind::Link
        } else if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            Kind::Folder
        } else {
            Kind::File
        },
        size: join(info.nFileSizeHigh, info.nFileSizeLow),
        modified_ns: ticks_to_ns(join(modified.dwHighDateTime, modified.dwLowDateTime)),
        file_id: (id != 0 && id != -1).then(|| id.to_le_bytes().to_vec()),
        attributes: info.dwFileAttributes,
    })
}

/// The drive letter or network share that holds a folder, and its size when it is connected.
pub fn drive(path: &Path) -> (String, Option<i64>) {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return (display_path(path), None);
    };
    let name = display_path(Path::new(prefix.as_os_str()));
    let root = wide(OsStr::new(&format!(r"{name}\")));
    let mut size = 0_u64;
    // SAFETY: the path ends with zero, and the one result asked for is writable.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut size, null_mut()) };
    let size = (ok != 0).then(|| i64::try_from(size).unwrap_or(i64::MAX));
    (name, size)
}

/// Identifies the drive that holds `path`, to notice a different disk under the same letter.
pub fn volume_id(path: &Path) -> io::Result<Option<String>> {
    let info = handle_information(&open_folder(path)?)?;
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

/// A path as it was stored: text, plus the exact UTF-16 when the text is not enough.
pub fn stored_path(text: &str, raw: Option<&[u8]>) -> PathBuf {
    let wide: Vec<u16> = match raw {
        Some(raw) => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect(),
        None => text.encode_utf16().collect(),
    };
    // No name can hold '/', and paths with the `\\?\` prefix accept only '\\'.
    let native: Vec<u16> = wide
        .into_iter()
        .map(|unit| {
            if unit == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                unit
            }
        })
        .collect();
    OsString::from_wide(&native).into()
}

/// The one true path of something that is open, with links on the way resolved.
fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0_u16; 1024];
    loop {
        // SAFETY: the handle is open, and the buffer is writable for the length given.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                0,
            )
        } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length < buffer.len() {
            return Ok(OsString::from_wide(&buffer[..length]).into());
        }
        buffer.resize(length + 1, 0);
    }
}

/// Opens a folder so that neither it nor a folder above it can be moved, deleted or swapped until the
/// result is dropped. Also gives its true path.
pub fn hold_folder(path: &Path) -> io::Result<(File, PathBuf)> {
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(path)?;
    if folder.metadata()?.file_type().is_symlink() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    let real = final_path(&folder)?;
    Ok((folder, real))
}

/// Opens a file to move it, without access to its contents. Fails while another program uses the file in a
/// way that does not allow it to be moved. Does not follow a link. Also gives its true path.
pub fn take_to_move(path: &Path) -> io::Result<(File, PathBuf)> {
    let file = OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path)?;
    let real = final_path(&file)?;
    Ok((file, real))
}

/// Gives a file from `take_to_move` a new place on the same drive. It is this very file that moves, even if
/// something else has its name by now. Never replaces a file and never copies one to another drive.
pub fn move_held(file: &File, _from: &Path, to: &Path) -> io::Result<()> {
    let name: Vec<u16> = to.as_os_str().encode_wide().collect();
    let start = offset_of!(FILE_RENAME_INFO, FileName);
    let bytes = start + (name.len() + 1) * size_of::<u16>();
    // Whole structures, so that the memory is aligned for one. The rest of it stays zero: no replacing, no
    // other folder handle, and an end for the name.
    let count = bytes.div_ceil(size_of::<FILE_RENAME_INFO>());
    // SAFETY: the structure is plain data, for which all zeros is valid.
    let mut memory: Vec<FILE_RENAME_INFO> = (0..count).map(|_| unsafe { zeroed() }).collect();
    memory[0].FileNameLength = (name.len() * size_of::<u16>()) as u32;
    // SAFETY: `memory` is at least `bytes` long, so the name fits behind the start of the structure. The
    // handle is open with the right to move the file.
    let moved = unsafe {
        let target = memory.as_mut_ptr().cast::<u8>().add(start).cast::<u16>();
        target.copy_from_nonoverlapping(name.as_ptr(), name.len());
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            memory.as_ptr().cast(),
            bytes as u32,
        )
    };
    if moved == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Opens a file to read it once more and then delete it. Nobody can change it while it is open, and it fails while
/// another program has it open for writing. Does not follow a link. Also gives its true path.
pub fn take_to_delete(path: &Path) -> io::Result<(File, PathBuf)> {
    let file = OpenOptions::new()
        .access_mode(DELETE | FILE_GENERIC_READ)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path)?;
    let real = final_path(&file)?;
    Ok((file, real))
}

/// Deletes a file from `take_to_delete`, for good. It is this very file that goes, whatever has its name by now.
/// Fails for a write-protected file.
pub fn delete_held(file: File, _path: &Path) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: the handle is open with the right to delete, and the structure has the size that is given.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    // The system deletes it when the last handle is closed.
    drop(file);
    Ok(())
}

/// Asks for no access to the contents, so this works while another program has the file locked.
pub fn inspect(path: &Path) -> io::Result<OnDisk> {
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(path)?;
    let metadata = file.metadata()?;
    Ok(OnDisk {
        path: final_path(&file)?,
        kind: if metadata.file_type().is_symlink() {
            Kind::Link
        } else if metadata.is_dir() {
            Kind::Folder
        } else {
            Kind::File
        },
        attributes: metadata.file_attributes(),
        executable: false,
    })
}

/// Whether ordinary Windows calls, which tidy up names, would reach this exact path. They drop dots
/// and spaces at the end of a name, so they could reach a different file.
pub fn is_plain(path: &Path) -> bool {
    let parts_are_plain = path.components().all(|part| match part {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.ends_with(['.', ' ']) && !name.contains(':')
        }
        Component::Prefix(_) | Component::RootDir => true,
        _ => false,
    });
    parts_are_plain && std::path::absolute(path).is_ok_and(|tidied| tidied == path)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Programs that run the file they are given. Opening a file with one of them would execute it.
const INTERPRETERS: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "wscript",
    "cscript",
    "mshta",
    "regsvr32",
    "regedit",
    "msiexec",
    "python",
    "pythonw",
    "py",
    "pyw",
    "node",
    "deno",
    "bun",
    "java",
    "javaw",
    "perl",
    "wperl",
    "ruby",
    "rubyw",
    "php",
    "php-win",
    "lua",
    "bash",
    "sh",
    "wsl",
    "autohotkey",
    "autohotkeyux",
    "autohotkey64",
    "autohotkey32",
    "autoit3",
];

/// Whether this PC would run a file of this type rather than show it.
pub fn would_run(extension: &str) -> bool {
    let dotted = format!(".{extension}");
    let in_path_ext = std::env::var("PATHEXT").is_ok_and(|list| {
        list.split(';')
            .any(|item| item.trim().eq_ignore_ascii_case(&dotted))
    });
    let kind = wide(OsStr::new(&dotted));
    // SAFETY: `kind` is a zero-terminated string that outlives the call.
    if in_path_ext || unsafe { AssocIsDangerous(kind.as_ptr()) } != 0 {
        return true;
    }
    // Something like `"%1" %*` starts the file itself.
    let runs_itself = association(&kind, ASSOCSTR_COMMAND).is_some_and(|command| {
        let command = command.trim_start_matches(['"', ' ']);
        command.starts_with('%') && !command.to_lowercase().contains(".exe")
    });
    runs_itself
        || association(&kind, ASSOCSTR_EXECUTABLE).is_some_and(|program| {
            let program = Path::new(&program).file_stem().unwrap_or_default();
            INTERPRETERS.contains(&program.to_string_lossy().to_lowercase().as_str())
        })
}

/// What Windows would use for this type. `None` when there is nothing, or a Store app.
fn association(kind: &[u16], question: ASSOCSTR) -> Option<String> {
    let mut buffer = vec![0_u16; 2048];
    let mut length = buffer.len() as u32;
    // SAFETY: `kind` ends with zero, and the buffer is writable for the length given.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            question,
            kind.as_ptr(),
            null(),
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    let end = buffer.iter().position(|unit| *unit == 0)?;
    (result == 0).then(|| String::from_utf16_lossy(&buffer[..end]))
}

pub fn has_no_app(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_NO_ASSOCIATION as i32)
}

/// The Windows shell needs a thread that is set up for it.
fn on_shell_thread(action: impl FnOnce() -> io::Result<()> + Send) -> io::Result<()> {
    let run = || {
        // SAFETY: matched by CoUninitialize below, on the same thread, when it succeeds.
        let started = unsafe {
            CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        let result = action();
        if started >= 0 {
            // SAFETY: see above.
            unsafe { CoUninitialize() };
        }
        result
    };
    std::thread::scope(|scope| {
        let thread = scope.spawn(run);
        thread
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the shell call failed")))
    })
}

/// The same as a double-click in Explorer. The path is passed as it is, not inside a command line, and
/// Windows still shows its own warning for files from the internet.
pub fn open_with_usual_app(path: &Path) -> io::Result<()> {
    let file = wide(path.as_os_str());
    on_shell_thread(move || {
        // SAFETY: plain data; zero means "not given" in every field.
        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpFile = file.as_ptr();
        // No working folder: with the file's own, the app might load a library planted beside it.
        info.nShow = SW_SHOWNORMAL;
        // SAFETY: the structure and the path it points to outlive the call.
        if unsafe { ShellExecuteExW(&mut info) } != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        // The person answered "no" to a question from Windows.
        if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            return Ok(());
        }
        Err(error)
    })
}

/// Opens the folder in Explorer with the file selected. The file itself is not touched.
pub fn show_in_folder(path: &Path) -> io::Result<()> {
    let file = wide(path.as_os_str());
    on_shell_thread(move || {
        let mut item = null_mut();
        // SAFETY: the path ends with zero, and `item` receives a list that is freed below.
        let mut result =
            unsafe { SHParseDisplayName(file.as_ptr(), null_mut(), &mut item, 0, null_mut()) };
        if result >= 0 {
            // SAFETY: `item` is a valid list. With no children given, it is selected in its parent.
            unsafe {
                result = SHOpenFolderAndSelectItems(item, 0, null(), 0);
                ILFree(item);
            }
        }
        if result >= 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(result))
        }
    })
}

pub fn is_in_use(error: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION
    matches!(error.raw_os_error(), Some(32 | 33))
}

/// The per-user application data folder already belongs to this account only.
pub fn create_private_folder(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

/// What cannot be asked counts as a PC on mains power without a full-screen app.
pub fn surroundings() -> Surroundings {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    // SAFETY: both are plain numbers, for which zero is a value.
    let (mut power, mut time): (SYSTEM_POWER_STATUS, SYSTEMTIME) =
        unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    let mut screen = 0;
    // SAFETY: each call only writes to the one value it is given.
    let (power_known, screen_known) = unsafe {
        GetLocalTime(&mut time);
        (
            GetSystemPowerStatus(&mut power) != 0,
            SHQueryUserNotificationState(&mut screen) >= 0,
        )
    };
    let busy = [
        QUNS_BUSY,
        QUNS_RUNNING_D3D_FULL_SCREEN,
        QUNS_PRESENTATION_MODE,
    ];
    Surroundings {
        // 0 is battery, 1 is mains power, 255 is not known.
        on_battery: power_known && power.ACLineStatus == 0,
        // 255 is not known.
        battery: (power_known && power.BatteryLifePercent <= 100)
            .then_some(power.BatteryLifePercent),
        full_screen: screen_known && busy.contains(&screen),
        minute: time.wHour * 60 + time.wMinute,
    }
}

/// Whether the person has locked Windows, such as with Win+L. What cannot be asked counts as not locked.
#[allow(unsafe_code)]
pub fn is_pc_locked() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
        WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
    };
    let (mut info, mut bytes) = (std::ptr::null_mut(), 0);
    // SAFETY: the call only writes to the two values. What it gives is read only when it is large enough and of
    // the one level that the structure describes, and is freed once.
    unsafe {
        let known = WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut bytes,
        ) != 0;
        if !known || info.is_null() {
            return false;
        }
        let mut locked = false;
        if bytes as usize >= size_of::<WTSINFOEXW>() {
            let facts = std::ptr::read_unaligned(info.cast::<WTSINFOEXW>());
            locked = facts.Level == 1
                && facts.Data.WTSInfoExLevel1.SessionFlags as u32 == WTS_SESSIONSTATE_LOCK;
        }
        WTSFreeMemory(info.cast());
        locked
    }
}

/// Seconds since the last key press or mouse move in this session.
#[allow(unsafe_code)]
pub fn idle_seconds() -> Option<i64> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the call only writes to `last`, which says how large it is. The other one takes nothing.
    let (known, now) = unsafe { (GetLastInputInfo(&mut last) != 0, GetTickCount()) };
    // Both count milliseconds and begin again at zero every 49 days.
    known.then(|| i64::from(now.wrapping_sub(last.dwTime) / 1000))
}

/// Lowers the priority of this thread. Windows gives a busy app in front its turn first.
pub fn set_priority(mode: Mode) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_LOWEST,
        THREAD_PRIORITY_NORMAL,
    };
    let priority = match mode {
        Mode::Eco => THREAD_PRIORITY_LOWEST,
        Mode::Balanced => THREAD_PRIORITY_BELOW_NORMAL,
        Mode::Performance => THREAD_PRIORITY_NORMAL,
    };
    // SAFETY: the handle stands for this thread and needs no closing. A refusal only leaves the thread
    // at its old priority.
    unsafe { SetThreadPriority(GetCurrentThread(), priority) };
}

thread_local! {
    /// Whether the notice of this thread was chosen.
    static CHOSEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Shows a notice from an icon near the clock, which goes away with it. This works without an installer;
/// Windows shows the program's own name and icon with the notice.
pub fn show_notice(title: String, text: String, silent: bool, on_click: Box<dyn FnOnce() + Send>) {
    let _ = std::thread::Builder::new()
        .name("notice".into())
        .spawn(move || {
            // SAFETY: everything the call needs lives in this thread until it returns.
            if unsafe { notice_until_gone(&title, &text, silent) } {
                on_click();
            }
        });
}

/// Messages from the icon carry this number.
const NOTICE: u32 = WM_APP + 1;

unsafe extern "system" fn notice_window(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let event = (long as u32) & 0xFFFF;
    let over = match message {
        WM_TIMER => true,
        NOTICE if matches!(event, NIN_BALLOONUSERCLICK | NIN_SELECT) => {
            CHOSEN.set(true);
            true
        }
        NOTICE => matches!(event, NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE),
        // SAFETY: passes on what Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, wide, long) },
    };
    if over {
        // SAFETY: only ends this thread's own message loop.
        unsafe { PostQuitMessage(0) };
    }
    0
}

/// Returns whether the person chose the notice.
///
/// # Safety
/// Must run on a thread without other windows.
unsafe fn notice_until_gone(title: &str, text: &str, silent: bool) -> bool {
    /// If Windows never says that the notice is gone, such as while the PC is locked.
    const LONGEST_MS: u32 = 60_000;
    // The icon that the build puts in the program.
    const OWN_ICON: PCWSTR = 32512 as PCWSTR;
    fn put(into: &mut [u16], text: &str) {
        let last = into.len() - 1;
        let mut at = 0;
        for letter in text.chars() {
            let mut units = [0; 2];
            let units = letter.encode_utf16(&mut units);
            if at + units.len() > last {
                break;
            }
            into[at..at + units.len()].copy_from_slice(units);
            at += units.len();
        }
    }
    // SAFETY: the class name and the structures outlive every call that reads them, the window belongs to
    // this thread, and the icon is removed before the window goes.
    unsafe {
        let class: Vec<u16> = "Neofile.Notice\0".encode_utf16().collect();
        let program = GetModuleHandleW(null());
        let mut kind: WNDCLASSW = zeroed();
        kind.lpfnWndProc = Some(notice_window);
        kind.hInstance = program;
        kind.lpszClassName = class.as_ptr();
        // Fails when an earlier notice registered it, which is fine.
        RegisterClassW(&kind);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            program,
            null(),
        );
        if window.is_null() {
            return false;
        }
        let mut icon: NOTIFYICONDATAW = zeroed();
        icon.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        icon.hWnd = window;
        icon.uID = 1;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        icon.uCallbackMessage = NOTICE;
        icon.hIcon = LoadIconW(program, OWN_ICON);
        if icon.hIcon.is_null() {
            icon.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        put(&mut icon.szTip, crate::PRODUCT_NAME);
        let mut chosen = false;
        if Shell_NotifyIconW(NIM_ADD, &icon) != 0 {
            icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &icon);
            icon.uFlags = NIF_INFO;
            let sound = if silent { NIIF_NOSOUND } else { NIIF_NONE };
            icon.dwInfoFlags = sound | NIIF_RESPECT_QUIET_TIME;
            put(&mut icon.szInfoTitle, title);
            put(&mut icon.szInfo, text);
            CHOSEN.set(false);
            if Shell_NotifyIconW(NIM_MODIFY, &icon) != 0
                && SetTimer(window, 1, LONGEST_MS, None) != 0
            {
                let mut message: MSG = zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&message);
                }
                chosen = CHOSEN.get();
            }
            Shell_NotifyIconW(NIM_DELETE, &icon);
        }
        DestroyWindow(window);
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surroundings_can_be_asked_for() {
        let around = surroundings();
        println!("{around:?}");
        assert!(around.minute < 24 * 60);
    }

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
    fn this_pc_says_which_types_run() {
        for extension in ["exe", "bat", "cmd", "com", "vbs", "msi", "reg"] {
            assert!(would_run(extension), "{extension}");
        }
        for extension in ["txt", "pdf", "png", "no-such-type"] {
            assert!(!would_run(extension), "{extension}");
        }
    }

    #[test]
    fn names_that_windows_would_change_are_not_plain() {
        for path in [
            r"C:\Docs\a.txt",
            r"\\nas\share\a b\c.txt",
            r"C:\Docs\ a.txt",
        ] {
            assert!(is_plain(Path::new(path)), "{path}");
        }
        for path in [
            r"C:\Docs\a.exe.",
            r"C:\Docs\a.txt ",
            r"C:\Docs.\a.txt",
            r"C:\Docs \a.txt",
            r"C:\Docs\a.txt:b",
            r"C:\Docs\..\a.txt",
            r"C:\Docs\NUL",
        ] {
            assert!(!is_plain(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn a_missing_file_is_an_error_and_starts_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("nothing.txt");
        assert!(open_with_usual_app(&path).is_err());
        assert!(show_in_folder(&path).is_err());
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
