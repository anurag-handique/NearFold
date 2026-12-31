//! Writing to the disk so that a crash leaves the old or the new, never half of one.

use crate::{Problem, Result, step};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Something unfinished. Only names with this ending are ever cleared away.
pub const PART: &str = "part";

/// A new file that must not exist yet. Only the person's own account can read it, where the system knows that.
pub fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Makes sure that a new name in the folder is on the disk too. Windows has no such call.
pub fn flush_folder(folder: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// Writes a whole small file under a temporary name first. Replaces the old one only when the new one is complete.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = path.with_added_extension(PART);
    let _ = fs::remove_file(&part);
    let written = (|| {
        let mut file = create(&part)?;
        file.write_all(bytes)?;
        step();
        file.sync_all()
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&part);
        return Err(error.into());
    }
    step();
    fs::rename(&part, path)?;
    step();
    flush_folder(path.parent().unwrap_or(Path::new(".")))
}

/// Reads a small file. A crafted one cannot use up the memory.
pub fn read(path: &Path, most: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut file = io::Read::take(File::open(path)?, most + 1);
    io::Read::read_to_end(&mut file, &mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(Problem::Damaged);
    }
    Ok(bytes)
}

/// Gives a finished file its name in the same folder, or the name with a number if it is taken. Never replaces one.
pub fn name(part: &Path, folder: &Path, name: &str) -> Result<PathBuf> {
    let name = safe_name(name);
    let (stem, end) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    for number in 1..10_000 {
        let path = folder.join(if number == 1 {
            name.clone()
        } else {
            format!("{stem} ({number}){end}")
        });
        // A second name for the same file fails if there is one already, and is there at once or not at all.
        let linked = fs::hard_link(part, &path);
        step();
        match linked {
            Ok(()) => {
                fs::remove_file(part)?;
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            // Memory sticks often know only one name for a file.
            Err(_) => {}
        }
        // An empty file holds the name, and only that one is replaced.
        match create(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
        if let Err(error) = fs::rename(part, &path) {
            let _ = fs::remove_file(&path);
            return Err(error.into());
        }
        return Ok(path);
    }
    Err(Problem::Taken)
}

/// The name as every system allows it, so that a vault from another PC cannot write anywhere else.
pub fn safe_name(name: &str) -> String {
    let mut safe: String = name
        .chars()
        .map(|letter| match letter {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            letter if letter.is_control() => '_',
            letter => letter,
        })
        .collect();
    safe.truncate(safe.floor_char_boundary(200));
    let safe = safe.trim_end_matches(['.', ' ']);
    let stem = safe.split('.').next().unwrap_or_default().trim_end();
    let device = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
        || stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && ["COM", "LPT"]
                .iter()
                .any(|name| stem.as_bytes()[..3].eq_ignore_ascii_case(name.as_bytes()));
    if safe.is_empty() || device {
        format!("_{safe}")
    } else {
        safe.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_never_lead_to_another_folder() {
        for (name, safe) in [
            ("lease.pdf", "lease.pdf"),
            ("../../x", ".._.._x"),
            ("C:\\x", "C__x"),
            ("a:b", "a_b"),
            ("..", "_"),
            ("", "_"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("a\u{0}\n.txt. ", "a__.txt"),
            ("किराया.pdf", "किराया.pdf"),
        ] {
            assert_eq!(safe_name(name), safe);
        }
        assert!(safe_name(&"é".repeat(500)).len() <= 200);
    }
}
