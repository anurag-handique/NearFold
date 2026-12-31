//! Opens a file with its usual app, or shows it in its folder, because the person asked for it.
//!
//! The index only says where a file was. Everything is checked again here, on the disk, at the moment
//! of use: the approved folder, every folder on the way, and the file. See docs/THREAT-MODEL.md.

use crate::error::{Error, ErrorCode, Result};
use crate::platform::{self, Kind};
use crate::policy;
use rusqlite::{Connection, OptionalExtension};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Hands a checked path to the operating system. Tests supply one that only takes notes.
pub trait Launcher {
    fn open(&self, path: &Path) -> io::Result<()>;
    fn reveal(&self, path: &Path) -> io::Result<()>;
}

/// The real one. Neither call uses a shell or builds a command line from a file name on Windows.
pub struct SystemLauncher;

impl Launcher for SystemLauncher {
    fn open(&self, path: &Path) -> io::Result<()> {
        platform::open_with_usual_app(path)
    }

    fn reveal(&self, path: &Path) -> io::Result<()> {
        platform::show_in_folder(path)
    }
}

/// Types that run, install, mount or change something, or that carry macros. A type missing here is
/// still refused when Windows itself calls it dangerous or would hand it to an interpreter.
const REFUSED: &[&str] = &[
    // Programs and libraries
    "exe",
    "com",
    "scr",
    "pif",
    "cpl",
    "dll",
    "ocx",
    "sys",
    "drv",
    "efi",
    "mui",
    "ax",
    "bin",
    "elf",
    "run",
    "appimage",
    "app",
    "command",
    "gadget",
    "xbap",
    "air",
    "jar",
    "jnlp",
    "class",
    "swf",
    // Installers and packages
    "msi",
    "msp",
    "mst",
    "msu",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appinstaller",
    "application",
    "appref-ms",
    "deb",
    "rpm",
    "pkg",
    "flatpakref",
    "snap",
    "apk",
    "vsix",
    "inf",
    "ins",
    "isp",
    "cab",
    "diagcab",
    "diagpkg",
    "ppkg",
    // Scripts
    "bat",
    "cmd",
    "ps1",
    "ps1xml",
    "ps2",
    "ps2xml",
    "psc1",
    "psc2",
    "psd1",
    "psm1",
    "pssc",
    "cdxml",
    "msh",
    "msh1",
    "msh2",
    "mshxml",
    "msh1xml",
    "msh2xml",
    "vb",
    "vbe",
    "vbs",
    "vbscript",
    "js",
    "jse",
    "mjs",
    "cjs",
    "ws",
    "wsc",
    "wsf",
    "wsh",
    "sct",
    "shb",
    "shs",
    "hta",
    "htc",
    "py",
    "pyc",
    "pyo",
    "pyw",
    "pyz",
    "pyzw",
    "pl",
    "pm",
    "rb",
    "rbw",
    "php",
    "phar",
    "lua",
    "tcl",
    "sh",
    "bash",
    "zsh",
    "fish",
    "csh",
    "ksh",
    "ahk",
    "au3",
    "a3x",
    "nsh",
    "reg",
    "bas",
    "fxp",
    "prg",
    "prf",
    "plg",
    "pcd",
    "ops",
    // Shortcuts and files that point somewhere else
    "lnk",
    "url",
    "website",
    "webloc",
    "desktop",
    "scf",
    "library-ms",
    "search-ms",
    "searchconnector-ms",
    "settingcontent-ms",
    "mad",
    "maf",
    "mag",
    "mam",
    "maq",
    "mar",
    "mas",
    "mat",
    "mau",
    "mav",
    "maw",
    "rdp",
    "rdg",
    "vnc",
    "remmina",
    // System consoles, help, settings, certificates and themes
    "msc",
    "chm",
    "hlp",
    "cnt",
    "its",
    "job",
    "theme",
    "themepack",
    "deskthemepack",
    "grp",
    "cer",
    "crt",
    "der",
    "p7b",
    "p12",
    "pfx",
    "xnk",
    "wsb",
    "udl",
    "pol",
    "admx",
    // Disk images
    "iso",
    "img",
    "vhd",
    "vhdx",
    "vmdk",
    "dmg",
    "wim",
    // Documents that carry macros or connect to data
    "docm",
    "dotm",
    "xlsm",
    "xltm",
    "xlsb",
    "xlam",
    "xla",
    "xll",
    "xlw",
    "xlm",
    "pptm",
    "potm",
    "ppsm",
    "ppam",
    "ppa",
    "sldm",
    "wll",
    "wwl",
    "iqy",
    "oqy",
    "dqy",
    "rqy",
    "slk",
    "ade",
    "adp",
    "mda",
    "mdb",
    "mde",
    "mdt",
    "mdw",
    "mdz",
    "accdb",
    "accde",
    "accda",
    "accdr",
    "accdt",
];

/// Whether this name may be opened. Shown to the person before they try, and checked again when they
/// do. Unclear names are refused: they can still be shown in their folder.
pub fn is_openable(name: &str) -> bool {
    // Windows drops dots and spaces at the end, so "tool.exe." would run "tool.exe". A colon would
    // name a hidden stream inside a file.
    if name.ends_with(['.', ' ']) || name.contains(':') || name.contains(char::is_control) {
        return false;
    }
    // Without a type, Windows may look for a program with the same name.
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    let extension = extension.to_lowercase();
    !REFUSED.contains(&extension.as_str()) && !platform::would_run(&extension)
}

/// A file found on the disk just now.
struct Found {
    path: PathBuf,
    attributes: u32,
    executable: bool,
    /// While this is held, Windows does not let the folder, or any folder above it, be moved or
    /// swapped for a link.
    _folder: File,
}

/// Where the index says a folder is.
pub struct FolderPlace {
    root: String,
    volume: Option<String>,
    folder: PathBuf,
}

/// Where the index says a file is.
pub struct Place {
    folder: FolderPlace,
    name: PathBuf,
}

fn moved() -> Error {
    Error::new(
        ErrorCode::NotAllowed,
        "Something else is now in this place. Scan the folder again.",
    )
}

impl FolderPlace {
    pub fn load(connection: &Connection, folder: i64) -> Result<Self> {
        connection
            .query_row(
                "SELECT r.path, r.volume_id, d.rel_path, d.rel_raw
                 FROM directories d JOIN scan_roots r ON r.id = d.root_id WHERE d.id = ?1",
                [folder],
                |row| {
                    let raw: Option<Vec<u8>> = row.get(3)?;
                    Ok(Self {
                        root: row.get(0)?,
                        volume: row.get(1)?,
                        folder: platform::stored_path(&row.get::<_, String>(2)?, raw.as_deref()),
                    })
                },
            )
            .optional()?
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::NotFound,
                    "This folder is no longer there. Scan again.",
                )
            })
    }

    /// The approved folder is checked first, then every folder on the way. While the file it gives is
    /// held, Windows does not let any of them be moved or swapped for a link.
    fn hold(&self) -> Result<(File, PathBuf)> {
        let root = policy::check_root(Path::new(&self.root), self.volume.as_deref()).map_err(
            |reason| match reason {
                "permission_denied" => denied(),
                "root_replaced" => Error::new(
                    ErrorCode::NotAllowed,
                    "A different drive or folder is now in the place of the one you added.",
                ),
                _ => Error::new(
                    ErrorCode::Unavailable,
                    "The folder or its drive is not connected.",
                ),
            },
        )?;
        let folder = root.join(&self.folder);
        let (held, real) = platform::hold_folder(&folder).map_err(explain)?;
        // The system's own answer to where it is. It differs if any part is now a link.
        if same(&real, &folder) {
            Ok((held, folder))
        } else {
            Err(moved())
        }
    }

    /// Whether there is nothing in it at all, hidden files included. False when that is not certain.
    pub fn is_empty(&self) -> bool {
        let Ok((_held, folder)) = self.hold() else {
            return false;
        };
        // Listing some cloud folders would ask the service for what is in them.
        let local = platform::inspect(&folder)
            .is_ok_and(|found| !platform::is_cloud_only_folder(found.attributes));
        let mut empty = true;
        local
            && platform::list_folder(&folder, &mut |_| {
                empty = false;
                false
            })
            .is_ok()
            && empty
    }

    pub fn reveal(&self, launcher: &dyn Launcher) -> Result<()> {
        let (_held, folder) = self.hold()?;
        show(Path::new(&platform::display_path(&folder)), launcher)
    }
}

fn show(path: &Path, launcher: &dyn Launcher) -> Result<()> {
    // Asked to show "tool.exe.", Windows would show "tool.exe".
    if !platform::is_plain(path) {
        return Err(Error::new(
            ErrorCode::NotAllowed,
            "This has a name that the system cannot show.",
        ));
    }
    launcher
        .reveal(path)
        .map_err(|_| Error::new(ErrorCode::Unavailable, "The folder could not be shown."))
}

impl Place {
    pub fn load(connection: &Connection, file: i64) -> Result<Self> {
        connection
            .query_row(
                "SELECT r.path, r.volume_id, d.rel_path, d.rel_raw, f.name, f.name_raw
                 FROM files f JOIN directories d ON d.id = f.dir_id
                 JOIN scan_roots r ON r.id = d.root_id
                 WHERE f.id = ?1 AND f.missing_ns IS NULL",
                [file],
                |row| {
                    let stored = |text: usize, raw: usize| -> rusqlite::Result<PathBuf> {
                        let raw: Option<Vec<u8>> = row.get(raw)?;
                        Ok(platform::stored_path(
                            &row.get::<_, String>(text)?,
                            raw.as_deref(),
                        ))
                    };
                    Ok(Self {
                        folder: FolderPlace {
                            root: row.get(0)?,
                            volume: row.get(1)?,
                            folder: stored(2, 3)?,
                        },
                        name: stored(4, 5)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(gone)
    }

    fn find(&self) -> Result<Found> {
        let (held, folder) = self.folder.hold()?;
        let path = folder.join(&self.name);
        let file = platform::inspect(&path).map_err(explain)?;
        // As for its folder: the system's own answer to where it is.
        if !same(&file.path, &path) || file.kind != Kind::File {
            return Err(moved());
        }
        Ok(Found {
            path: PathBuf::from(platform::display_path(&file.path)),
            attributes: file.attributes,
            executable: file.executable,
            _folder: held,
        })
    }

    pub fn open(&self, launcher: &dyn Launcher) -> Result<()> {
        let found = self.find()?;
        let name = found.path.file_name().unwrap_or_default().to_string_lossy();
        if found.executable || !is_openable(&name) || !platform::is_plain(&found.path) {
            return Err(Error::new(
                ErrorCode::NotOpenable,
                "Nearfold does not open programs, scripts or unclear file types. Use Show in folder.",
            ));
        }
        if platform::is_cloud_only(found.attributes) {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "This file is only in the cloud, and opening it would download it. Use Show in folder.",
            ));
        }
        launcher.open(&found.path).map_err(|error| {
            let message = if platform::has_no_app(&error) {
                "No app on this PC is set to open this type of file. Use Show in folder."
            } else {
                "The file could not be opened. Use Show in folder."
            };
            Error::new(ErrorCode::Unavailable, message)
        })
    }

    pub fn reveal(&self, launcher: &dyn Launcher) -> Result<()> {
        let found = self.find()?;
        show(&found.path, launcher)
    }
}

pub(crate) fn same(one: &Path, other: &Path) -> bool {
    // As paths, so that a separator at the end does not count.
    let key = |path| PathBuf::from(platform::compare_key(&platform::display_path(path)));
    // Names that are not valid Unicode can look alike once they are turned into text.
    key(one) == key(other) && (one.to_str().is_some() && other.to_str().is_some() || one == other)
}

pub fn gone() -> Error {
    Error::new(
        ErrorCode::NotFound,
        "This file is no longer there. Scan the folder again.",
    )
}

fn denied() -> Error {
    Error::new(
        ErrorCode::PermissionDenied,
        "You do not have permission to use this file's folder.",
    )
}

fn explain(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => gone(),
        io::ErrorKind::PermissionDenied => denied(),
        _ => Error::new(
            ErrorCode::Unavailable,
            "This file cannot be reached right now.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_open_and_everything_that_could_run_does_not() {
        for name in [
            "letter.pdf",
            "photo.JPG",
            "notes.txt",
            "many.dots.docx",
            "tool.exe.txt",
            ".notes.md",
            "invoice \u{202e}fdp.exe.txt",
            "हिन्दी.txt",
        ] {
            assert!(is_openable(name), "{name}");
        }
        for name in [
            "tool.exe",
            "TOOL.EXE",
            "photo.jpg.exe",
            "tool.exe.",
            "tool.exe ",
            "tool.exe. .",
            "notes.txt:tool.exe",
            "notes.txt:",
            "tool",
            "tool.",
            ".",
            "",
            "a.txt\n",
            "invoice.pdf.lnk",
        ] {
            assert!(!is_openable(name), "{name:?}");
        }
        for extension in REFUSED {
            assert!(!is_openable(&format!("a.{extension}")), "{extension}");
            assert!(!is_openable(&format!("a.pdf.{}", extension.to_uppercase())));
        }
    }
}
