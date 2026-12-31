//! Files that go into the encrypted vault (ADV-05). This module lends out the listed file, removes the original
//! once the person approved that, and takes everything about it out of the index. The encryption is somewhere else.

use crate::copies::Peek;
use crate::policy::ExclusionKind;
use crate::scanner::reason;
use crate::{Engine, Error, ErrorCode, Index, Result, platform};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::fs::File;
use std::path::Path;

/// A listed file, to be copied into the vault. Nothing is open yet.
pub struct Original {
    peek: Peek,
    pub name: String,
    /// Its path, as text to show.
    pub shown: String,
    pub modified_ms: Option<i64>,
    /// It lies in the folder of a service that copies files to other computers.
    pub synced: bool,
}

/// Names of folders that such services make. A copy that they already have stays where it is.
const SYNCED: [&str; 8] = [
    "onedrive",
    "dropbox",
    "google drive",
    "my drive",
    "icloud drive",
    "iclouddrive",
    "nextcloud",
    "syncthing",
];

fn is_synced(path: &Path) -> bool {
    path.parent().unwrap_or(path).components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        SYNCED.iter().any(|name| {
            part.strip_prefix(name)
                // "OneDrive - Company", but not "Onedrivers".
                .is_some_and(|rest| !rest.starts_with(|letter: char| letter.is_alphanumeric()))
        })
    })
}

fn why(problem: &str) -> Error {
    let (code, text) = match problem {
        "changed" => (
            ErrorCode::NotAllowed,
            "The file has changed since the last scan. Scan the folder again first.",
        ),
        "cloud_only" => (
            ErrorCode::NotAllowed,
            "The file is only in the cloud. Nearfold does not download it.",
        ),
        "permission_denied" => (
            ErrorCode::PermissionDenied,
            "The system does not allow this, or the file is write-protected.",
        ),
        "in_use" => (
            ErrorCode::Unavailable,
            "Another program is using the file. Close it there first.",
        ),
        "not_found" | "unavailable" => (ErrorCode::NotFound, "The file is not there any more."),
        _ => (ErrorCode::Unavailable, "The file could not be read."),
    };
    Error::new(code, text)
}

impl Original {
    /// Opens it for reading, if it is still the file that is listed. No links, and nothing that is only in a cloud.
    pub fn open(&self) -> Result<File> {
        self.peek.open().map_err(why)
    }

    pub fn size(&self) -> i64 {
        self.peek.size()
    }
}

impl Engine {
    pub fn original(&self, id: i64) -> Result<Original> {
        self.with(|index| {
            let file = index.get_file(id)?;
            let peek = index.peek(id)?;
            let path = peek.path();
            Ok(Original {
                name: file.file.name,
                shown: peek.shown_path(),
                modified_ms: peek.modified_ns().map(|time| time / 1_000_000),
                synced: is_synced(&path),
                peek,
            })
        })
    }

    /// Deletes a file whose contents have this hash, and then everything the index holds about it. The caller has
    /// the approval, and has just checked that the vault's copy is complete. This does not go to the Recycle Bin.
    pub fn remove_original(&self, id: i64, hash: &[u8; 32]) -> Result<()> {
        let peek = self.with(|index| index.peek(id))?;
        let listed = peek.open().map_err(why)?;
        let path = peek.path();
        // While it is held like this, no other program on Windows can change it.
        let (mut held, _) = platform::take_to_delete(&path).map_err(|error| why(reason(&error)))?;
        let same = platform::facts(&listed).ok() == platform::facts(&held).ok();
        if !same || !peek.unchanged(&held) {
            return Err(why("changed"));
        }
        drop(listed);
        let mut found = blake3::Hasher::new();
        found
            .update_reader(&mut held)
            .map_err(|error| why(reason(&error)))?;
        if found.finalize() != *hash || !peek.unchanged(&held) {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "The file is not the same as the copy in the vault any more, so it stays.",
            ));
        }
        platform::delete_held(held, &path).map_err(|error| why(reason(&error)))?;
        self.with(|index| index.forget_file(id))
    }

    /// Leaves a folder out of every scan, when it is inside one that Nearfold may read. The rule gets the folder's
    /// one true path, because Windows also knows folders by short names, which no scan ever meets.
    pub fn leave_out(&self, folder: &Path) -> Result<()> {
        let folder = std::fs::canonicalize(folder)?;
        self.with(|index| {
            let approved = index.list_roots()?.iter().any(|root| {
                crate::policy::is_same_or_inside(&folder, Path::new(&root.display_path))
            });
            if approved {
                let path = platform::display_path(&folder);
                // It says no when the rule is there already.
                let _ = index.add_exclusion(None, ExclusionKind::Path, &path);
            }
            Ok(())
        })
    }
}

impl Index {
    /// Takes a file, its text, its tags and notes and its former places out of the index, and out of the unused
    /// parts of the index file.
    pub fn forget_file(&self, id: i64) -> Result<()> {
        self.change(|connection| {
            let transaction =
                Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
            forget(&transaction, id)?;
            transaction.commit()?;
            // Also out of the log that SQLite writes first. A search that is running can delay this until the
            // next time the log is emptied.
            connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
            Ok(())
        })
    }
}

fn forget(connection: &Connection, id: i64) -> Result<()> {
    let path: Option<(String, String, String)> = connection
        .query_row(
            "SELECT r.path, d.rel_path, f.name FROM files f JOIN directories d ON d.id = f.dir_id
             JOIN scan_roots r ON r.id = d.root_id WHERE f.id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((root, folder, name)) = path else {
        return Ok(());
    };
    // Names are deleted from the search index only in name otherwise, until it is tidied up.
    connection.execute(
        "INSERT INTO files_fts(files_fts, rank) VALUES ('secure-delete', 1)",
        [],
    )?;
    connection.execute("DELETE FROM documents WHERE file_id = ?1", [id])?;
    connection.execute("DELETE FROM marked_files WHERE file_id = ?1", [id])?;
    connection.execute("DELETE FROM trail WHERE file = ?1", [id])?;
    connection.execute("DELETE FROM files WHERE id = ?1", [id])?;
    let shown = platform::display_folder(&root, &folder);
    let shown = platform::display_path(&Path::new(&shown).join(name));
    connection.execute("DELETE FROM scan_errors WHERE path = ?1", [shown])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_sync_services_are_known_by_name() {
        for (path, synced) in [
            ("/home/a/OneDrive/Taxes/a.pdf", true),
            ("/home/a/OneDrive - Harbour Print/a.pdf", true),
            ("/home/a/Dropbox (Personal)/a.pdf", true),
            ("/home/a/Onedrivers/a.pdf", false),
            ("/home/a/Documents/dropbox.pdf", false),
            ("/home/a/Documents/a.pdf", false),
        ] {
            assert_eq!(is_synced(Path::new(path)), synced, "{path}");
        }
    }
}
