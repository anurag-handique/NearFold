//! What is inside a ZIP or RAR file, shown one folder at a time. The list comes from the same separate process that
//! reads documents. Nothing is unpacked and nothing is kept in the index.

use crate::copies::Peek;
use crate::error::{Error, Result};
use crate::texts::DocumentReader;
use crate::types::{ArchiveItem, ArchivePage, ArchiveRow};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const PAGE: usize = 200;
/// The longest name that Windows and Linux allow. A longer one is only shown.
const MAX_NAME: usize = 255;

/// The last archive that was listed, so that going from folder to folder does not read it again.
pub struct Listing {
    file: i64,
    size: i64,
    modified_ns: Option<i64>,
    items: Vec<Item>,
    complete: bool,
}

struct Item {
    /// The names of the folders on the way, then its own.
    path: Vec<String>,
    about: ArchiveItem,
}

impl Item {
    fn new(about: ArchiveItem) -> Self {
        let mut path: Vec<_> = parts(&about.name).map(clean).collect();
        if path.is_empty() && !about.folder {
            // Counted, so it has to be visible as well.
            path.push('\u{fffd}'.to_string());
        }
        Self { path, about }
    }
}

/// Uses `last` when it is about the same version of the same file.
pub fn list(
    last: &mut Option<Listing>,
    reader: &dyn DocumentReader,
    peek: &Peek,
    (file, name): (i64, &str),
    folder: &str,
    cursor: Option<&str>,
) -> Result<ArchivePage> {
    let from = cursor
        .map_or(Ok(0), str::parse)
        .map_err(|_| Error::invalid("The next page could not be found."))?;
    let known = last.as_ref().is_some_and(|last| {
        (last.file, last.size, last.modified_ns) == (file, peek.size(), peek.modified_ns())
    });
    if !known {
        *last = None;
        match read(reader, peek, name) {
            Ok((items, complete)) => {
                *last = Some(Listing {
                    file,
                    size: peek.size(),
                    modified_ns: peek.modified_ns(),
                    items,
                    complete,
                });
            }
            Err(problem) => {
                return Ok(ArchivePage {
                    problem: Some(problem.to_owned()),
                    ..ArchivePage::default()
                });
            }
        }
    }
    let listing = last.as_ref().expect("listed above");
    Ok(listing.page(folder, from))
}

fn read(
    reader: &dyn DocumentReader,
    peek: &Peek,
    name: &str,
) -> std::result::Result<(Vec<Item>, bool), &'static str> {
    let file = peek.open()?;
    let mut items = Vec::new();
    // The reader has a time limit of its own.
    let complete = reader.list(name, &file, &AtomicBool::new(false), &mut |about| {
        items.push(Item::new(about));
    })?;
    if !peek.unchanged(&file) {
        return Err("changed");
    }
    Ok((items, complete))
}

pub fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
}

/// Letters that change the order of others could make a program look like a picture.
pub fn clean(name: &str) -> String {
    let hidden = |letter: char| {
        letter.is_control() || matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    name.chars()
        .take(MAX_NAME)
        .map(|letter| if hidden(letter) { '\u{fffd}' } else { letter })
        .collect()
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

impl Listing {
    fn page(&self, folder: &str, from: usize) -> ArchivePage {
        let place: Vec<&str> = parts(folder).collect();
        let mut folders: BTreeMap<&str, ArchiveRow> = BTreeMap::new();
        let mut files = Vec::new();
        for Item { path, about } in &self.items {
            let inside = path.len() > place.len() && path.iter().zip(&place).all(|(a, b)| a == b);
            if !inside {
                continue;
            }
            let name = &path[place.len()];
            let own = path.len() == place.len() + 1;
            if own && !about.folder {
                files.push(ArchiveRow {
                    name: name.clone(),
                    extension: extension(name),
                    folder: false,
                    size: about.size,
                    files: 1,
                    modified: about.modified.clone(),
                    note: note(about),
                });
                continue;
            }
            let row = folders.entry(name).or_insert_with(|| ArchiveRow {
                name: name.clone(),
                folder: true,
                ..ArchiveRow::default()
            });
            if !about.folder {
                row.size = row.size.saturating_add(about.size);
                row.files += 1;
            }
            if about.unsafe_name {
                row.note = Some("unsafe_name");
            }
            row.modified = row.modified.take().max(about.modified.clone());
        }
        files.sort_by_cached_key(|row| row.name.to_lowercase());
        let mut folders: Vec<_> = folders.into_values().collect();
        folders.sort_by_cached_key(|row| row.name.to_lowercase());
        let all = folders.len() + files.len();
        let whole = self.items.iter().filter(|item| !item.about.folder);
        ArchivePage {
            problem: None,
            items: folders
                .into_iter()
                .chain(files)
                .skip(from)
                .take(PAGE)
                .collect(),
            next_cursor: (from + PAGE < all).then(|| (from + PAGE).to_string()),
            files: whole.clone().count() as i64,
            size: whole.fold(0, |total: i64, item| total.saturating_add(item.about.size)),
            nested: self.items.iter().any(|item| item.about.nested),
            complete: self.complete,
        }
    }
}

fn note(about: &ArchiveItem) -> Option<&'static str> {
    if about.unsafe_name {
        Some("unsafe_name")
    } else if about.link {
        Some("link")
    } else if about.nested {
        Some("nested")
    } else if about.encrypted {
        Some("password")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, size: i64) -> Item {
        Item::new(ArchiveItem {
            name: name.into(),
            folder: name.ends_with('/'),
            size,
            unsafe_name: name.contains(".."),
            nested: name.ends_with(".zip"),
            ..ArchiveItem::default()
        })
    }

    fn names(page: &ArchivePage) -> Vec<(&str, i64, Option<&str>)> {
        page.items
            .iter()
            .map(|row| (row.name.as_str(), row.size, row.note))
            .collect()
    }

    #[test]
    fn one_folder_is_shown_at_a_time() {
        let listing = Listing {
            file: 1,
            size: 1,
            modified_ns: None,
            complete: true,
            items: vec![
                item("b.txt", 1),
                item("Trip/", 0),
                item("Trip/day 1/a.jpg", 20),
                item("Trip/c.jpg", 3),
                item("./A.zip", 4),
                item("../../out.txt", 5),
                item("empty/", 0),
            ],
        };
        let top = listing.page("", 0);
        assert_eq!(
            names(&top),
            [
                ("..", 5, Some("unsafe_name")),
                ("empty", 0, None),
                ("Trip", 23, None),
                ("A.zip", 4, Some("nested")),
                ("b.txt", 1, None),
            ]
        );
        assert_eq!((top.files, top.size), (5, 33));
        assert_eq!(
            names(&listing.page("Trip", 0)),
            [("day 1", 20, None), ("c.jpg", 3, None)]
        );
        assert_eq!(names(&listing.page("Trip/day 1", 0)), [("a.jpg", 20, None)]);
        assert!(listing.page("Tri", 0).items.is_empty());
    }

    #[test]
    fn a_long_folder_comes_in_pages() {
        let listing = Listing {
            file: 1,
            size: 1,
            modified_ns: None,
            complete: true,
            items: (0..PAGE as i64 + 5)
                .map(|number| item(&format!("{number:04}.txt"), 1))
                .collect(),
        };
        let first = listing.page("", 0);
        assert_eq!(
            (first.items.len(), first.next_cursor.as_deref()),
            (PAGE, Some("200"))
        );
        let rest = listing.page("", PAGE);
        assert_eq!((rest.items.len(), rest.next_cursor), (5, None));
    }

    #[test]
    fn names_cannot_hide_what_they_are() {
        assert_eq!(
            clean("photo\u{202e}gpj.exe\n"),
            "photo\u{fffd}gpj.exe\u{fffd}"
        );
        assert_eq!(clean(&"é".repeat(400)).chars().count(), MAX_NAME);
    }
}
