//! What a scan skips needs no scan when it changes.

use std::path::{Path, PathBuf};

/// The skip rules. Always put Nearfold's own data folder in `folders`: a scan writes there, so without it
/// every scan could lead to the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ignore {
    /// Full paths, in the same form as the watched folder's.
    pub folders: Vec<PathBuf>,
    /// Folders with these names, wherever they are.
    pub folder_names: Vec<String>,
    /// File types, without the dot.
    pub extensions: Vec<String>,
}

impl Ignore {
    /// Whether a change at `path`, inside the watched folder `top`, can be left out. `is_folder` is asked
    /// only when it matters. It gives `None` when nothing is there any more; such a change counts, because
    /// it may have been a folder full of files.
    pub(crate) fn covers(
        &self,
        top: &Path,
        path: &Path,
        is_folder: impl FnOnce() -> Option<bool>,
    ) -> bool {
        if self.folders.iter().any(|folder| is_inside(path, folder)) {
            return true;
        }
        let Ok(inside) = path.strip_prefix(top) else {
            return false;
        };
        let named = |name: &std::ffi::OsStr| {
            let name = key(&name.to_string_lossy());
            self.folder_names.iter().any(|one| key(one) == name)
        };
        let mut above = inside.components();
        let Some(last) = above.next_back() else {
            return false;
        };
        if above.any(|part| named(part.as_os_str())) {
            return true;
        }
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase());
        let by_type = extension.is_some_and(|found| {
            self.extensions
                .iter()
                .any(|one| one.to_lowercase() == found)
        });
        let by_name = named(last.as_os_str());
        if !by_type && !by_name {
            return false;
        }
        match is_folder() {
            Some(true) => by_name,
            Some(false) => by_type,
            None => false,
        }
    }
}

fn is_inside(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().next().is_some()
        && folder.components().all(|part| {
            parts.next().is_some_and(|other| {
                key(&other.as_os_str().to_string_lossy())
                    == key(&part.as_os_str().to_string_lossy())
            })
        })
}

/// How this system compares names.
fn key(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_scan_skips_is_left_out() {
        let top = Path::new("/top");
        let ignore = Ignore {
            folders: vec!["/top/data".into()],
            folder_names: vec!["node_modules".into()],
            extensions: vec!["tmp".into()],
        };
        let covers = |path: &str, is_folder| ignore.covers(top, Path::new(path), || is_folder);
        assert!(covers("/top/data", Some(true)));
        assert!(covers("/top/data/index.db-wal", Some(false)));
        assert!(!covers("/top/data2/a", Some(false)));
        assert!(covers("/top/a/node_modules/b/c.txt", Some(false)));
        assert!(covers("/top/node_modules", Some(true)));
        assert!(!covers("/top/node_modules", Some(false)), "a file");
        assert!(covers("/top/a.TMP", Some(false)));
        assert!(!covers("/top/a.tmp", Some(true)), "a folder");
        assert!(!covers("/top/a.tmp", None), "it may have been a folder");
        assert!(!covers("/top/a.tmp/b.txt", Some(false)));
        assert!(!covers("/top", Some(true)));
        assert_eq!(covers("/top/DATA/x", Some(false)), cfg!(windows));
    }
}
