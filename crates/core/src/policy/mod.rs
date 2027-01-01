//! Which folders may be read, and what is left out of them.

use crate::error::{Error, ErrorCode, Result};
use crate::platform::{self, Entry, Kind};
use crate::settings;
use crate::types::Exclusion;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Folder names and file types skipped at first. The person can remove them.
const DEFAULT_NAMES: &[&str] = &["node_modules", "__pycache__", ".git", ".cache"];
const DEFAULT_EXTENSIONS: &[&str] = &["tmp", "temp", "crdownload", "part", "partial"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionKind {
    /// One folder or file, by its full path.
    Path,
    /// Every folder with this name.
    DirName,
    /// Every file of this type.
    Extension,
}

impl ExclusionKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::DirName => "dir_name",
            Self::Extension => "extension",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "path" => Self::Path,
            "dir_name" => Self::DirName,
            _ => Self::Extension,
        }
    }
}

/// Folders of the system, installed programs, caches and browsers. Tests supply their own.
#[derive(Debug, Clone, Default)]
pub struct SystemFolders(pub Vec<PathBuf>);

impl SystemFolders {
    pub fn of_this_computer() -> Self {
        Self(platform::system_folders())
    }
}

/// Compares whole path parts, so `C:\Docs` does not contain `C:\Docs2`.
pub fn is_same_or_inside(path: &Path, folder: &Path) -> bool {
    let parts = |path: &Path| -> Vec<String> {
        PathBuf::from(platform::display_path(path))
            .components()
            .filter(|part| !matches!(part, Component::CurDir))
            .map(|part| platform::compare_key(&part.as_os_str().to_string_lossy()))
            .collect()
    };
    let (path, folder) = (parts(path), parts(folder));
    !folder.is_empty() && path.starts_with(&folder)
}

/// Resolves the chosen folder to its one true path and refuses places Nearfold must not read.
pub fn approve_root(
    chosen: &Path,
    existing: &[String],
    system: &SystemFolders,
    own_data: &Path,
) -> Result<PathBuf> {
    let refuse = |message: String| Err(Error::new(ErrorCode::NotAllowed, message));
    let canonical = fs::canonicalize(chosen)
        .map_err(|error| Error::new(Error::from(error).code, "That folder could not be opened."))?;
    if !fs::metadata(&canonical)?.is_dir() {
        return Err(Error::invalid("Choose a folder, not a file."));
    }
    if system
        .0
        .iter()
        .any(|folder| is_same_or_inside(&canonical, folder))
    {
        return refuse(
            "That folder belongs to the system, to programs or to app data. Choose a folder with \
             your own files."
                .into(),
        );
    }
    if is_same_or_inside(&canonical, own_data) {
        return refuse("That folder holds Nearfold's own index.".into());
    }
    for path in existing {
        let other = Path::new(path);
        if is_same_or_inside(&canonical, other) {
            return refuse(format!("That folder is already covered by {path}."));
        }
        if is_same_or_inside(other, &canonical) {
            return refuse(format!(
                "That folder contains {path}, which is already added. Remove {path} first."
            ));
        }
    }
    Ok(canonical)
}

/// Refuses every folder but `only`, when there is one.
pub fn check_only(folder: &Path, only: Option<&Path>) -> Result<()> {
    let Some(only) = only else { return Ok(()) };
    let same = match (fs::canonicalize(folder), fs::canonicalize(only)) {
        (Ok(folder), Ok(only)) => folder == only,
        _ => false,
    };
    if same {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::NotAllowed,
        "This is a test version. It works only with its own made-up files.",
    ))
}

/// Confirms that an approved folder is still there, on the same drive, and not a link elsewhere.
pub fn check_root(path: &Path, volume: Option<&str>) -> std::result::Result<PathBuf, &'static str> {
    let canonical = fs::canonicalize(path).map_err(|error| match error.kind() {
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ => "root_unavailable",
    })?;
    // Windows refuses this for a folder that may not be listed.
    let found = platform::volume_id(&canonical).map_err(|error| match error.kind() {
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ => "root_unavailable",
    })?;
    if path_key(&canonical) == path_key(path) && (volume.is_none() || volume == found.as_deref()) {
        Ok(canonical)
    } else {
        Err("root_replaced")
    }
}

/// Checks a skip rule and puts it in the form it is stored in.
pub fn clean_pattern(kind: ExclusionKind, pattern: &str) -> Result<String> {
    let text = pattern.trim();
    if text.is_empty() || text.len() > 4096 || text.contains('\0') {
        return Err(Error::invalid("Enter what should be skipped."));
    }
    match kind {
        ExclusionKind::Path => {
            let path = Path::new(text);
            if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
                return Err(Error::invalid("Enter the full path."));
            }
            // One spelling: this system's separators, and none at the end.
            Ok(platform::display_path(
                &path.components().collect::<PathBuf>(),
            ))
        }
        ExclusionKind::DirName | ExclusionKind::Extension => {
            if text.contains(['/', '\\', '*', '?']) {
                return Err(Error::invalid(
                    "Enter a plain name, without a path or wildcards.",
                ));
            }
            if kind == ExclusionKind::DirName {
                return if text.trim_matches('.').is_empty() {
                    Err(Error::invalid("Enter the name of a folder."))
                } else {
                    Ok(text.to_owned())
                };
            }
            let extension = text.trim_start_matches('.').to_lowercase();
            // Files have one type, the part after the last dot. An empty rule would skip every
            // file without a type.
            if extension.is_empty() || extension.contains('.') {
                return Err(Error::invalid("Enter one file type, such as iso."));
            }
            Ok(extension)
        }
    }
}

/// Adds the default skip rules to a new index.
pub fn add_defaults(connection: &Connection) -> Result<()> {
    let mut insert = connection
        .prepare("INSERT INTO exclusions (root_id, kind, pattern) VALUES (NULL, ?1, ?2)")?;
    for name in DEFAULT_NAMES {
        insert.execute((ExclusionKind::DirName.as_str(), name))?;
    }
    for extension in DEFAULT_EXTENSIONS {
        insert.execute((ExclusionKind::Extension.as_str(), extension))?;
    }
    Ok(())
}

/// Adds the default rules that are not there yet.
pub fn add_missing_defaults(connection: &Connection) -> Result<()> {
    add_defaults(connection)?;
    connection.execute(
        "DELETE FROM exclusions WHERE id NOT IN
             (SELECT min(id) FROM exclusions GROUP BY root_id, kind, pattern)",
        [],
    )?;
    Ok(())
}

pub fn list_exclusions(connection: &Connection) -> Result<Vec<Exclusion>> {
    let mut select =
        connection.prepare("SELECT id, root_id, kind, pattern FROM exclusions ORDER BY id")?;
    let rows = select.query_map([], |row| {
        Ok(Exclusion {
            id: row.get(0)?,
            root_id: row.get(1)?,
            kind: ExclusionKind::parse(&row.get::<_, String>(2)?),
            pattern: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The skip rules for one scan, fixed when it starts.
pub struct Policy {
    skip_hidden: bool,
    names: HashSet<String>,
    extensions: HashSet<String>,
    paths: HashSet<String>,
    /// Only the person's own rules can name a file, so most scans need not build file paths.
    has_path_rules: bool,
}

impl Policy {
    pub fn load(
        connection: &Connection,
        root_id: i64,
        system: &SystemFolders,
        own_data: &Path,
    ) -> Result<Self> {
        let mut policy = Self {
            skip_hidden: settings::is_on(connection, settings::SKIP_HIDDEN)?,
            names: HashSet::new(),
            extensions: HashSet::new(),
            paths: HashSet::from([path_key(own_data)]),
            has_path_rules: false,
        };
        if settings::is_on(connection, settings::SKIP_SYSTEM)? {
            policy
                .paths
                .extend(system.0.iter().map(|path| path_key(path)));
            let names = platform::SYSTEM_FOLDER_NAMES;
            policy
                .names
                .extend(names.iter().map(|name| platform::compare_key(name)));
        }
        for rule in list_exclusions(connection)? {
            if rule.root_id.is_some_and(|id| id != root_id) {
                continue;
            }
            match rule.kind {
                ExclusionKind::Path => {
                    policy.paths.insert(path_key(Path::new(&rule.pattern)));
                    policy.has_path_rules = true;
                }
                ExclusionKind::DirName => {
                    policy.names.insert(platform::compare_key(&rule.pattern));
                }
                ExclusionKind::Extension => {
                    policy.extensions.insert(rule.pattern);
                }
            }
        }
        Ok(policy)
    }

    /// `extension` is lower case and has no dot. `folder` holds the entry.
    pub fn skips(&self, entry: &Entry, extension: &str, folder: &Path) -> bool {
        if self.skip_hidden && entry.hidden {
            return true;
        }
        let is_folder = entry.kind == Kind::Folder;
        let by_kind = if is_folder {
            let name = platform::compare_key(&entry.name.to_string_lossy());
            self.names.contains(&name)
        } else {
            self.extensions.contains(extension)
        };
        by_kind
            || (is_folder || self.has_path_rules)
                && self.paths.contains(&path_key(&folder.join(&entry.name)))
    }
}

/// The skip rules that hold for documents inside a ZIP file: names of folders and file types.
pub struct InsideRules {
    names: HashSet<String>,
    extensions: HashSet<String>,
}

impl InsideRules {
    /// For the ZIP files of the approved folder that holds `file`.
    pub fn load(connection: &Connection, file: i64) -> Result<Self> {
        let root: i64 = connection.query_row(
            "SELECT d.root_id FROM files f JOIN directories d ON d.id = f.dir_id WHERE f.id = ?1",
            [file],
            |row| row.get(0),
        )?;
        let (mut names, mut extensions) = (HashSet::new(), HashSet::new());
        for rule in list_exclusions(connection)? {
            if rule.root_id.is_some_and(|id| id != root) {
                continue;
            }
            match rule.kind {
                ExclusionKind::DirName => names.insert(platform::compare_key(&rule.pattern)),
                ExclusionKind::Extension => extensions.insert(rule.pattern),
                ExclusionKind::Path => false,
            };
        }
        Ok(Self { names, extensions })
    }

    /// `name` is the full name of an item, with `/` between folders.
    pub fn skips(&self, name: &str) -> bool {
        let (folders, file) = name.rsplit_once('/').unwrap_or(("", name));
        let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
        self.extensions.contains(&extension.to_lowercase())
            || folders
                .split('/')
                .any(|folder| self.names.contains(&platform::compare_key(folder)))
    }
}

fn path_key(path: &Path) -> String {
    platform::compare_key(&platform::display_path(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approve(chosen: &Path, existing: &[&Path], system: &[&Path]) -> Result<PathBuf> {
        let existing: Vec<String> = existing
            .iter()
            .map(|path| platform::display_path(&fs::canonicalize(path).unwrap()))
            .collect();
        let system = SystemFolders(
            system
                .iter()
                .map(|path| fs::canonicalize(path).unwrap())
                .collect(),
        );
        approve_root(chosen, &existing, &system, Path::new("no such data folder"))
    }

    #[test]
    fn overlapping_folders_are_refused_but_similar_names_are_not() {
        let temp = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let path = temp.path().join(name);
            fs::create_dir_all(&path).unwrap();
            path
        };
        let (docs, inside, similar) = (make("Docs"), make("Docs/Work"), make("Docs2"));

        assert!(approve(&docs, &[], &[]).is_ok());
        assert!(approve(&similar, &[&docs], &[]).is_ok());
        for (chosen, existing) in [(&docs, &docs), (&inside, &docs), (&docs, &inside)] {
            let error = approve(chosen, &[existing], &[]).unwrap_err();
            assert_eq!(error.code, ErrorCode::NotAllowed);
        }
        // The same folder written another way.
        assert!(approve(&docs.join("Work/.."), &[&docs], &[]).is_err());
        if cfg!(windows) {
            assert!(approve(&temp.path().join("DOCS"), &[&docs], &[]).is_err());
        }
    }

    #[test]
    fn system_folders_files_and_missing_folders_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let system = temp.path().join("System/Deep");
        fs::create_dir_all(&system).unwrap();
        let file = temp.path().join("file.txt");
        fs::write(&file, "x").unwrap();

        let parent = temp.path().join("System");
        assert!(approve(&system, &[], &[&parent]).is_err());
        assert_eq!(
            approve(&file, &[], &[]).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        let missing = approve(&temp.path().join("nothing"), &[], &[]).unwrap_err();
        assert_eq!(missing.code, ErrorCode::NotFound);
        // A drive that contains system folders is fine; they are skipped inside it.
        assert!(approve(temp.path(), &[], &[&parent]).is_ok());
    }

    #[test]
    fn skip_rules_are_checked_and_tidied() {
        let clean = clean_pattern;
        assert_eq!(clean(ExclusionKind::Extension, " .ISO ").unwrap(), "iso");
        assert_eq!(
            clean(ExclusionKind::DirName, "Old stuff").unwrap(),
            "Old stuff"
        );
        assert!(clean(ExclusionKind::DirName, r"a\b").is_err());
        for bad in ["*", ".", "..", "tar.gz"] {
            assert!(clean(ExclusionKind::Extension, bad).is_err(), "{bad}");
        }
        assert!(clean(ExclusionKind::DirName, "..").is_err());
        if cfg!(windows) {
            assert_eq!(
                clean(ExclusionKind::Path, "C:/Docs/Old/").unwrap(),
                r"C:\Docs\Old"
            );
            assert!(clean(ExclusionKind::Path, r"C:\Docs\..\Old").is_err());
        }
        assert!(clean(ExclusionKind::Path, "relative").is_err());
        assert!(clean(ExclusionKind::DirName, "  ").is_err());
    }

    #[test]
    fn this_computer_has_system_folders_to_skip() {
        assert!(SystemFolders::of_this_computer().0.len() > 3);
    }
}
