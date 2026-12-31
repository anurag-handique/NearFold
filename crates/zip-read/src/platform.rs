//! Windows marks files that came from the internet, and warns before it opens them. Unpacking must not
//! wash that mark off. Other systems have no such mark, and there everything here does nothing.

use std::path::Path;

/// The mark of a ZIP file, to be passed on to everything that is unpacked from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark(Vec<u8>);

#[cfg(windows)]
const LONGEST: u64 = 64 << 10;

#[cfg(windows)]
fn stream(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(":Zone.Identifier");
    name.into()
}

impl Mark {
    /// The mark of the file at `path`, if it has one.
    #[cfg(windows)]
    pub fn of(path: &Path) -> Option<Self> {
        use std::io::Read;
        let mut mark = Vec::new();
        let file = std::fs::File::open(stream(path)).ok()?;
        file.take(LONGEST).read_to_end(&mut mark).ok()?;
        (!mark.is_empty()).then_some(Self(mark))
    }

    /// The mark of the file at `path`, if it has one.
    #[cfg(not(windows))]
    pub fn of(_path: &Path) -> Option<Self> {
        None
    }

    /// False when the mark could not be written, for example on a FAT drive, which cannot hold one.
    #[cfg(windows)]
    pub(crate) fn put(&self, path: &Path) -> bool {
        std::fs::write(stream(path), &self.0).is_ok()
    }

    #[cfg(not(windows))]
    pub(crate) fn put(&self, _path: &Path) -> bool {
        true
    }
}
