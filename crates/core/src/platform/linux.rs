//! Linux. Not yet compiled or run by us; see APP-04 in docs/FEATURES.md.

use super::{Facts, Kind, Listed, OnDisk, list_with_std, to_ns};
use crate::scanner::{Mode, Surroundings};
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

/// No attribute says this here.
pub const CLOUD_ONLY: u32 = 0;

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
        } else if metadata.is_dir() {
            Kind::Folder
        } else {
            Kind::Other
        },
        attributes: 0,
        executable: metadata.mode() & 0o111 != 0,
    })
}

/// Opens a file to know it by its identity while it is moved. Here another program that uses it is no
/// obstacle.
pub fn take_to_move(path: &Path) -> io::Result<(File, PathBuf)> {
    open_to_read(path)
}

/// Gives a file from `take_to_move` a new place on the same drive. Never replaces a file and never copies one
/// to another drive; a drive that cannot promise that gives an error. The name is checked against the open
/// file right before, but Linux leaves a short gap between the two.
#[allow(unsafe_code)]
pub fn move_held(file: &File, from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::{CString, c_char, c_int, c_uint};
    unsafe extern "C" {
        fn renameat2(
            from_folder: c_int,
            from: *const c_char,
            to_folder: c_int,
            to: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    const AT_FDCWD: c_int = -100;
    const RENAME_NOREPLACE: c_uint = 1;
    if file_id(&fs::symlink_metadata(from)?) != file_id(&file.metadata()?) {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both names are valid and end with a zero, and the call only reads them.
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            from.as_ptr(),
            AT_FDCWD,
            to.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Opens a file to read it once more and then delete it. Here another program can still change it meanwhile.
pub fn take_to_delete(path: &Path) -> io::Result<(File, PathBuf)> {
    open_to_read(path)
}

/// Deletes a file from `take_to_delete`, for good. The name is checked against the open file right before, but
/// Linux leaves a short gap between the two.
pub fn delete_held(file: File, path: &Path) -> io::Result<()> {
    if file_id(&fs::symlink_metadata(path)?) != file_id(&file.metadata()?) {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    fs::remove_file(path)
}

/// Opens a file for reading only. Also gives its true path. Refuses a link and anything that is not an
/// ordinary file.
pub fn open_to_read(path: &Path) -> io::Result<(File, PathBuf)> {
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    let file = File::open(path)?;
    // A link that took its place in between leads to another file.
    if file_id(&file.metadata()?) != file_id(&before) {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    Ok((file, fs::canonicalize(path)?))
}

pub fn facts(file: &File) -> io::Result<Facts> {
    let metadata = file.metadata()?;
    Ok(Facts {
        kind: if metadata.is_file() {
            Kind::File
        } else {
            Kind::Other
        },
        size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        modified_ns: metadata.modified().ok().and_then(to_ns),
        file_id: file_id(&metadata),
        attributes: 0,
    })
}

/// The mount point that holds a folder. Its size would need another library, so it stays unknown.
pub fn drive(path: &Path) -> (String, Option<i64>) {
    let device = |path: &Path| fs::metadata(path).map(|metadata| metadata.dev()).ok();
    let mut mount = path;
    if let Some(here) = device(path) {
        while let Some(parent) = mount.parent().filter(|parent| device(parent) == Some(here)) {
            mount = parent;
        }
    }
    (display_path(mount), None)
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

/// Every desktop has its own way to say this, and none is chosen yet.
pub fn idle_seconds() -> Option<i64> {
    None
}

/// What cannot be asked counts as a PC on mains power. Full-screen apps are not noticed on Linux.
#[allow(unsafe_code)]
pub fn surroundings() -> Surroundings {
    use std::ffi::{c_int, c_long};
    // struct tm of the C library, whose fields after the hour are not used here.
    #[repr(C)]
    #[derive(Default)]
    struct Time {
        _second: c_int,
        minute: c_int,
        hour: c_int,
        _rest: [c_long; 8],
    }
    unsafe extern "C" {
        fn time(result: *mut c_long) -> c_long;
        fn localtime_r(time: *const c_long, result: *mut Time) -> *mut Time;
    }
    let mut now = Time::default();
    // SAFETY: `time` allows no place for its result, and `Time` is larger than the struct that is filled.
    unsafe {
        let seconds = time(std::ptr::null_mut());
        localtime_r(&seconds, &mut now);
    }
    Surroundings {
        on_battery: on_battery(Path::new("/sys/class/power_supply")),
        battery: battery(Path::new("/sys/class/power_supply")),
        full_screen: false,
        minute: u16::try_from(now.hour * 60 + now.minute).unwrap_or(0),
    }
}

/// On battery when one is being used up and no mains supply is connected.
fn on_battery(supplies: &Path) -> bool {
    let mut used = false;
    for supply in fs::read_dir(supplies).into_iter().flatten().flatten() {
        let read = |name: &str| fs::read_to_string(supply.path().join(name)).unwrap_or_default();
        match read("type").trim() {
            "Mains" if read("online").trim() == "1" => return false,
            // The battery of a mouse or keyboard says "Device".
            "Battery" if read("scope").trim() != "Device" => {
                used |= read("status").trim() == "Discharging";
            }
            _ => {}
        }
    }
    used
}

/// How full the PC's battery is. With several, the emptiest.
fn battery(supplies: &Path) -> Option<u8> {
    fs::read_dir(supplies)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|supply| {
            let read =
                |name: &str| fs::read_to_string(supply.path().join(name)).unwrap_or_default();
            (read("type").trim() == "Battery" && read("scope").trim() != "Device")
                .then(|| read("capacity").trim().parse::<u8>().ok())
                .flatten()
        })
        .min()
}

/// Lowers the priority of this thread; on Linux each thread has its own. An app may not raise it again,
/// so a change from Eco to a faster mode reaches full speed with the next job.
#[allow(unsafe_code)]
pub fn set_priority(mode: Mode) {
    use std::ffi::c_int;
    unsafe extern "C" {
        fn setpriority(which: c_int, who: u32, priority: c_int) -> c_int;
    }
    const PRIO_PROCESS: c_int = 0;
    let nice = match mode {
        Mode::Eco => 19,
        Mode::Balanced => 10,
        Mode::Performance => 0,
    };
    // SAFETY: takes numbers only, and 0 means the calling thread. A refusal changes nothing.
    unsafe { setpriority(PRIO_PROCESS, 0, nice) };
}

/// Linux has no one way to ask.
pub fn is_pc_locked() -> bool {
    false
}

/// Asks the desktop to show a notice, with the small program that most desktops include. Without it no
/// notice appears. The desktop does not say when it is chosen.
pub fn show_notice(title: String, text: String, silent: bool, _on_click: Box<dyn FnOnce() + Send>) {
    // The text may hold simple markup, so names are written in a way that cannot be taken for it.
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let started = Command::new("notify-send")
        .arg(format!("--app-name={}", crate::PRODUCT_NAME))
        .args(silent.then_some("--hint=boolean:suppress-sound:true"))
        .args(["--", &title, &text])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = started {
        let _ = std::thread::Builder::new()
            .name("notice".into())
            .spawn(move || child.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_counts_only_without_mains_power() {
        let temp = tempfile::tempdir().unwrap();
        let supply = |name: &str, facts: &[(&str, &str)]| {
            let folder = temp.path().join(name);
            fs::create_dir_all(&folder).unwrap();
            for (fact, value) in facts {
                fs::write(folder.join(fact), format!("{value}\n")).unwrap();
            }
        };
        assert!(!on_battery(&temp.path().join("missing")));
        supply(
            "mouse",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("status", "Discharging"),
            ],
        );
        assert!(!on_battery(temp.path()));
        supply("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
        supply("AC", &[("type", "Mains"), ("online", "0")]);
        assert!(on_battery(temp.path()));
        supply("AC", &[("online", "1")]);
        assert!(!on_battery(temp.path()));
        assert!(surroundings().minute < 24 * 60);
    }
}
