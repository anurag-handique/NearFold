//! The container that Word, Excel and PowerPoint files share: a ZIP of XML files that point to each
//! other through "relationships".

use crate::guard::{Guard, Result, Source, Stop, Unpacked};
use crate::types::{Limits, Reason};
use crate::xml::{Node, Xml};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use zip::ZipArchive;
use zip::result::ZipError;

/// Office files have at most a few thousand items. Their directory is held in memory.
const MAX_ITEMS: usize = 20_000;
const DIRECTORY_BYTES: u64 = 16 << 20;
/// Styles and relationships are held in memory, unlike the text itself.
const SMALL_PART: u64 = 32 << 20;
/// Entries of one kind, such as styles. Excel stops at 65,490 cell formats.
pub const MAX_RECORDS: usize = 100_000;

pub struct Package<'a, R> {
    zip: ZipArchive<Source<'a, R>>,
    guard: &'a Guard<'a>,
    /// Item numbers by lower-case path: the format says that case does not matter.
    items: HashMap<String, usize>,
}

pub struct Relation {
    /// The last word of the type, such as `slide`. The rest differs between format versions.
    pub kind: String,
    pub path: String,
}

pub type Relations = HashMap<String, Relation>;

impl<'a, R: Read + Seek> Package<'a, R> {
    pub fn open(input: R, limits: &Limits, guard: &'a Guard<'a>) -> Result<Self> {
        let mut source = Source::new(input, guard)?;
        if source.size() > limits.office_file_bytes {
            return Err(Reason::TooLarge.into());
        }
        check_signature(&mut source, guard)?;
        guard.directory_left.set(Some(DIRECTORY_BYTES));
        let zip = ZipArchive::new(source).map_err(|_| guard.explain(Reason::Damaged))?;
        guard.directory_left.set(None);
        if zip.len() > MAX_ITEMS {
            return Err(Reason::TooManyEntries.into());
        }
        // Two items with one name: different programs would show different documents.
        let mut items = HashMap::with_capacity(zip.len());
        let twice = zip.file_names_raw().enumerate().any(|(index, name)| {
            let name = String::from_utf8_lossy(name).to_lowercase();
            let name = name.replace('\\', "/");
            items
                .insert(name.trim_start_matches('/').to_owned(), index)
                .is_some()
        });
        if twice || zip.has_duplicate_names() {
            return Err(Reason::Hostile.into());
        }
        Ok(Self { zip, guard, items })
    }

    /// Opens one XML file. `None` if there is no such item.
    pub fn xml(&mut self, path: &str) -> Result<Option<Xml<'_>>> {
        self.open_item(path, u64::MAX)
    }

    /// The same for a file whose content will be held in memory.
    pub fn small_xml(&mut self, path: &str) -> Result<Option<Xml<'_>>> {
        self.open_item(path, SMALL_PART)
    }

    fn open_item(&mut self, path: &str, limit: u64) -> Result<Option<Xml<'_>>> {
        let Some(&index) = self.items.get(&path.to_lowercase()) else {
            return Ok(None);
        };
        let guard = self.guard;
        let encrypted = self
            .zip
            .by_index_data(index)
            .is_ok_and(|entry| entry.encrypted());
        if encrypted {
            return Err(Reason::PasswordProtected.into());
        }
        let file = self.zip.by_index(index).map_err(|error| {
            guard.explain(match error {
                ZipError::UnsupportedArchive(_) | ZipError::CompressionMethodNotSupported(_) => {
                    Reason::Unsupported
                }
                _ => Reason::Damaged,
            })
        })?;
        let input = Unpacked {
            packed: file.compressed_size(),
            inner: file,
            guard,
            count: 0,
            limit,
        };
        Ok(Some(Xml::new(Box::new(input), guard)))
    }

    /// Finds the main document. `root` is the name of its outermost element, which tells a Word file
    /// from an Excel file whatever the file is called.
    pub fn main_part(&mut self, root: &str) -> Result<String> {
        let path = self
            .relations("")?
            .into_values()
            .find(|relation| relation.kind == "officeDocument")
            .map(|relation| relation.path)
            .ok_or(Reason::WrongType)?;
        let mut xml = self.xml(&path)?.ok_or(Reason::Damaged)?;
        loop {
            match xml.next()? {
                Node::Open(tag) if tag.name() == root => return Ok(path),
                Node::Open(_) => return Err(Reason::WrongType.into()),
                Node::End => return Err(Reason::Damaged.into()),
                Node::Close(_) | Node::Text(_) => {}
            }
        }
    }

    /// What `path` points to inside this file. Links to anywhere else are left out, so nothing can
    /// follow them.
    pub fn relations(&mut self, path: &str) -> Result<Relations> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let slash = if folder.is_empty() { "" } else { "/" };
        let mut found = Relations::new();
        let Some(mut xml) = self.small_xml(&format!("{folder}{slash}_rels/{name}.rels"))? else {
            return Ok(found);
        };
        loop {
            match xml.next()? {
                Node::Open(tag) if tag.name() == "Relationship" => {
                    if tag.get("TargetMode").as_deref() == Some("External") {
                        continue;
                    }
                    let (Some(id), Some(kind), Some(target)) =
                        (tag.get("Id"), tag.get("Type"), tag.get("Target"))
                    else {
                        continue;
                    };
                    let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
                    let path = resolve(folder, &target);
                    found.insert(id, Relation { kind, path });
                    if found.len() > MAX_RECORDS {
                        return Err(Reason::Hostile.into());
                    }
                }
                Node::End => return Ok(found),
                _ => {}
            }
        }
    }

    /// A damaged slide, sheet or note costs only itself. Anything worse, such as a limit, ends the
    /// file. Returns true if the piece was read.
    pub fn tolerate(&self, result: Result<()>) -> Result<bool> {
        match result {
            Ok(()) => Ok(true),
            Err(Stop::Because(Reason::Damaged | Reason::Unsupported))
                if !self.guard.must_stop() =>
            {
                Ok(false)
            }
            Err(stop) => Err(stop),
        }
    }
}

/// `target` seen from `folder`. It stays a name to look up among the items, never a path on disk.
fn resolve(folder: &str, target: &str) -> String {
    let base = if target.starts_with('/') { "" } else { folder };
    let mut parts: Vec<&str> = Vec::new();
    for part in base.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// Password-protected files and the formats before 2007 share another container.
fn check_signature<R: Read + Seek>(source: &mut Source<'_, R>, guard: &Guard<'_>) -> Result<()> {
    let unreadable = |_| guard.explain(Reason::Unreadable);
    let mut start = Vec::new();
    source
        .by_ref()
        .take(8)
        .read_to_end(&mut start)
        .map_err(unreadable)?;
    if start.starts_with(b"PK") {
        return source
            .seek(SeekFrom::Start(0))
            .map(drop)
            .map_err(unreadable);
    }
    if start != b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" {
        return Err(Reason::WrongType.into());
    }
    let wanted: Vec<u8> = "EncryptedPackage"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut window = Vec::new();
    loop {
        // Keep the end of the last block, in case the name lies across two.
        let kept = window.len().min(wanted.len());
        window.drain(..window.len() - kept);
        let read = source
            .by_ref()
            .take(64 << 10)
            .read_to_end(&mut window)
            .map_err(unreadable)?;
        if window.windows(wanted.len()).any(|part| part == wanted) {
            return Err(Reason::PasswordProtected.into());
        }
        if read == 0 {
            return Err(Reason::Unsupported.into());
        }
    }
}
