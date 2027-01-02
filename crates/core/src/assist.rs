//! What the AI parts may read from the index, and plans for what a person accepts from them. Text goes to
//! them only in pieces with a limit, and what comes back becomes a plan like every other one: nothing moves
//! before the person approves it.

use crate::code;
use crate::error::{Error, ErrorCode, Result};
use crate::meaning;
use crate::organise::{self, Draft, Move};
use crate::platform;
use crate::search::{self, Binds};
use crate::texts::read_place;
use crate::types::{FileRow, FoundText, Plan, PlanItem, SearchQuery, SortBy};
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A summary of a folder covers the newest of its files.
const FILES: i64 = 100;
/// Of the passages that are given to a summary. It reads a small part of this, and says so.
const MOST_BYTES: usize = 1024 * 1024;
const LOOSE: i64 = 500;
const PLACES: usize = 1000;

/// A file and the start of its text, for a suggestion.
#[derive(Clone, PartialEq)]
pub struct ReadFile {
    pub file: FileRow,
    /// Year and month of the last change.
    pub modified: Option<(u16, u8)>,
    /// Empty when no text was read from it.
    pub text: String,
}

/// Leaves out the name and the text.
impl std::fmt::Debug for ReadFile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ReadFile({})", self.file.id)
    }
}

/// Text of some files, or of the files in a folder and below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextOf {
    Files(Vec<i64>),
    Folder(i64),
    /// Code in a folder and below it, what says most about it first.
    Code(i64),
}

/// Where a file would go.
#[derive(Clone, PartialEq, Eq)]
pub struct Place {
    pub file: i64,
    /// Below the folder that is organised, with '/' between names. `None` leaves the file where it is.
    pub folder: Option<String>,
    /// `None` keeps the name.
    pub name: Option<String>,
}

fn not_listed() -> Error {
    Error::new(ErrorCode::NotFound, "That file is no longer listed.")
}

fn row(connection: &Connection, id: i64) -> Result<FileRow> {
    connection
        .prepare_cached(search::ONE_FILE)?
        .query_row([id], search::read_row)
        .optional()?
        .ok_or_else(not_listed)
}

/// The text of the document itself, without documents inside it.
fn start_of(connection: &Connection, file: i64, most: usize) -> Result<String> {
    let mut select = connection.prepare_cached(
        "SELECT text FROM passages WHERE file_id = ?1 AND inside IS NULL ORDER BY id",
    )?;
    let mut rows = select.query([file])?;
    let mut text = String::new();
    while text.len() < most
        && let Some(row) = rows.next()?
    {
        text.push_str(row.get_ref(0)?.as_str().unwrap_or_default());
        text.push('\n');
    }
    text.truncate(text.floor_char_boundary(most));
    Ok(text)
}

const MONTH: &str = "SELECT strftime('%Y %m', modified_ns / 1000000000, 'unixepoch', 'localtime')
     FROM files WHERE id = ?1";

pub fn read_file(connection: &Connection, id: i64, most: usize) -> Result<ReadFile> {
    let month: Option<String> = connection
        .prepare_cached(MONTH)?
        .query_row([id], |row| row.get(0))
        .optional()?
        .flatten();
    Ok(ReadFile {
        file: row(connection, id)?,
        modified: month.and_then(|month| {
            let (year, month) = month.split_once(' ')?;
            Some((year.parse().ok()?, month.parse().ok()?))
        }),
        text: start_of(connection, id, most)?,
    })
}

/// The files that lie directly in a folder, and the names of the folders in it. True when there are more files.
pub fn loose_files(
    connection: &Connection,
    folder: i64,
    most: usize,
) -> Result<(Vec<ReadFile>, Vec<String>, bool)> {
    let mut ids = connection
        .prepare_cached(
            "SELECT id FROM files WHERE dir_id = ?1 AND missing_ns IS NULL AND name_raw IS NULL
                 AND name NOT LIKE '~$%'
             ORDER BY name COLLATE NOCASE LIMIT ?2",
        )?
        .query_map((folder, LOOSE + 1), |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let more = ids.len() as i64 > LOOSE;
    ids.truncate(LOOSE as usize);
    let files = ids
        .into_iter()
        .map(|id| read_file(connection, id, most))
        .collect::<Result<_>>()?;
    let folders = connection
        .prepare_cached(
            "SELECT rel_path FROM directories WHERE parent_id = ?1 AND rel_raw IS NULL",
        )?
        .query_map([folder], |row| row.get::<_, String>(0))?
        .map(|path| Ok(path?.rsplit('/').next().unwrap_or_default().to_owned()))
        .collect::<Result<_>>()?;
    Ok((files, folders, more))
}

/// Passages in reading order, file by file, the newest file of a folder first. True when there is more text.
pub fn passages(connection: &Connection, of: &TextOf) -> Result<(Vec<FoundText>, bool)> {
    let moment = connection.unchecked_transaction()?;
    let (files, mut more) = match of {
        TextOf::Files(files) => (
            files.iter().copied().take(FILES as usize).collect(),
            files.len() > FILES as usize,
        ),
        TextOf::Code(id) => code::to_explain(&moment, *id)?,
        TextOf::Folder(id) => {
            let mut files: Vec<i64> = moment
                .prepare_cached(
                    "SELECT f.id FROM directories top
                     JOIN directories d ON d.root_id = top.root_id AND d.rel_raw IS NULL
                         AND (d.id = top.id OR top.rel_path = ''
                              OR substr(d.rel_path, 1, length(top.rel_path) + 1) = top.rel_path || '/')
                     JOIN files f ON f.dir_id = d.id JOIN documents t ON t.file_id = f.id
                     WHERE top.id = ?1 AND f.missing_ns IS NULL
                         AND EXISTS (SELECT 1 FROM passages p WHERE p.file_id = f.id)
                     ORDER BY f.modified_ns DESC, f.id LIMIT ?2",
                )?
                .query_map((id, FILES + 1), |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<i64>>>()?;
            let more = files.len() as i64 > FILES;
            files.truncate(FILES as usize);
            (files, more)
        }
    };
    let mut found = Vec::new();
    let share = MOST_BYTES / files.len().max(1);
    for id in files {
        let file = row(&moment, id)?;
        let title = meaning::title(&moment, id, &file.name)?;
        let mut select = moment.prepare_cached(
            "SELECT id, text, kind, number, label, confidence, inside FROM passages
             WHERE file_id = ?1 ORDER BY id",
        )?;
        let mut rows = select.query([id])?;
        let mut bytes = 0;
        while let Some(row) = rows.next()? {
            if bytes >= share {
                more = true;
                break;
            }
            let mut text: String = row.get(1)?;
            if text.len() > share {
                text.truncate(text.floor_char_boundary(share));
                more = true;
            }
            bytes += text.len();
            found.push(FoundText {
                similarity: None,
                piece: row.get(0)?,
                id: row.get(0)?,
                file: file.clone(),
                place: read_place(row, 2)?,
                title: title.clone(),
                text,
            });
        }
    }
    Ok((found, more))
}

/// Folders with one of these words in their own name, the approved folders first. At most `most`.
pub fn folders_named(
    connection: &Connection,
    words: &[String],
    most: usize,
) -> Result<Vec<(i64, String)>> {
    let mut select = connection.prepare_cached(
        "SELECT d.id, r.path, d.rel_path FROM directories d JOIN scan_roots r ON r.id = d.root_id
         WHERE d.rel_raw IS NULL AND r.status <> 'unavailable' ORDER BY d.rel_path <> '', d.id",
    )?;
    let words: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let mut rows = select.query([])?;
    let mut found = Vec::new();
    while found.len() < most
        && let Some(row) = rows.next()?
    {
        let (root, path): (String, String) = (row.get(1)?, row.get(2)?);
        let name = match path.rsplit('/').next() {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => root
                .rsplit(['/', '\\'])
                .find(|part| !part.is_empty())
                .unwrap_or(&root)
                .to_owned(),
        };
        let lower = name.to_lowercase();
        if path.is_empty() || words.iter().any(|word| lower.contains(word)) {
            found.push((row.get(0)?, name));
        }
    }
    Ok(found)
}

/// Files with exactly this name, or with this name before their type. Those with the whole name come alone.
pub fn files_called(
    connection: &Connection,
    name: &str,
    root: Option<i64>,
    most: usize,
) -> Result<Vec<FileRow>> {
    let begins = name
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    let mut binds = Binds::default();
    let (whole, longer) = (binds.text(name), binds.text(format!("{begins}.%")));
    let query = SearchQuery {
        root_id: root,
        ..SearchQuery::default()
    };
    let conditions = search::filters(connection, &query, &mut binds)?.join(" AND ");
    let mut select = connection.prepare_cached(&format!(
        "SELECT f.id, f.name FROM files f WHERE {conditions} AND f.name_raw IS NULL
             AND (f.name = {whole} COLLATE NOCASE OR f.name LIKE {longer} ESCAPE '!')
         ORDER BY f.modified_ns DESC, f.id"
    ))?;
    let mut rows = select.query(params_from_iter(binds.0))?;
    let wanted = name.to_lowercase();
    let (mut whole, mut before) = (Vec::new(), Vec::new());
    while let Some(row) = rows.next()? {
        let (id, name): (i64, String) = (row.get(0)?, row.get(1)?);
        let name = name.to_lowercase();
        if name == wanted {
            whole.push(id);
        } else if name
            .rsplit_once('.')
            .is_some_and(|(stem, _)| stem == wanted)
        {
            before.push(id);
        }
    }
    let found = if whole.is_empty() { before } else { whole };
    found
        .into_iter()
        .take(most)
        .map(|id| row(connection, id))
        .collect()
}

/// Folders with exactly this name.
pub fn folders_called(connection: &Connection, name: &str, most: usize) -> Result<Vec<i64>> {
    let wanted = name.to_lowercase();
    Ok(
        folders_named(connection, std::slice::from_ref(&wanted), usize::MAX)?
            .into_iter()
            .filter(|(_, name)| name.to_lowercase() == wanted)
            .map(|(id, _)| id)
            .take(most)
            .collect(),
    )
}

/// The places for files that go to a new folder. It is made beside them, or in the approved folder if they are not
/// together.
pub fn into_new_folder(
    connection: &Connection,
    files: &[i64],
    name: &str,
) -> Result<(i64, Vec<Place>)> {
    if !neofile_rules::is_name(name) {
        return Err(Error::invalid("A folder cannot have this name."));
    }
    let top = top_of(connection, files)?;
    let mut around: Option<String> = None;
    for file in files {
        let here: String = connection
            .prepare_cached(
                "SELECT d.rel_path FROM files f JOIN directories d ON d.id = f.dir_id WHERE f.id = ?1",
            )?
            .query_row([file], |row| row.get(0))?;
        if around.get_or_insert_with(|| here.clone()) != &here {
            around = Some(String::new());
            break;
        }
    }
    let folder = match around.as_deref() {
        None | Some("") => name.to_owned(),
        Some(around) => organise::join(around, name),
    };
    let places = files
        .iter()
        .map(|file| Place {
            file: *file,
            folder: Some(folder.clone()),
            name: None,
        })
        .collect();
    Ok((top, places))
}

/// The approved folder that all of these files are in, as a folder that can be organised.
pub fn top_of(connection: &Connection, files: &[i64]) -> Result<i64> {
    let mut top = None;
    for file in files {
        let found: i64 = connection
            .prepare_cached(
                "SELECT top.id FROM files f JOIN directories d ON d.id = f.dir_id
                 JOIN directories top ON top.root_id = d.root_id AND top.rel_path = '' AND top.rel_raw IS NULL
                 WHERE f.id = ?1",
            )?
            .query_row([file], |row| row.get(0))
            .optional()?
            .ok_or_else(not_listed)?;
        if *top.get_or_insert(found) != found {
            return Err(Error::invalid(
                "The files are in different folders of Neofile. Change them one folder at a time.",
            ));
        }
    }
    top.ok_or_else(|| Error::invalid("Choose a file first."))
}

/// Where the files go when all of them move to one folder: that folder's approved folder, and the places.
pub fn into_folder(connection: &Connection, files: &[i64], to: i64) -> Result<(i64, Vec<Place>)> {
    let target = organise::folder(connection, to)?;
    let top = top_of(connection, files)?;
    if organise::folder(connection, top)?.root_id != target.root_id {
        return Err(Error::invalid(
            "The files and that folder are in different folders of Neofile. Files move only inside one of them.",
        ));
    }
    let places = files
        .iter()
        .map(|file| Place {
            file: *file,
            folder: Some(target.relative.clone()),
            name: None,
        })
        .collect();
    Ok((top, places))
}

/// A folder of the index: its number, and its path as it is shown.
pub fn folder_name(connection: &Connection, id: i64) -> Result<String> {
    connection
        .prepare_cached(
            "SELECT r.path, d.rel_path FROM directories d JOIN scan_roots r ON r.id = d.root_id WHERE d.id = ?1",
        )?
        .query_row([id], |row| {
            Ok(platform::display_folder(
                &row.get::<_, String>(0)?,
                &row.get::<_, String>(1)?,
            ))
        })
        .optional()?
        .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is no longer listed. Scan again."))
}

/// The plan for places that a person was offered. The names are checked again here, whoever made them.
/// Changes nothing.
pub fn plan(connection: &Connection, id: i64, base: i64, places: &[Place]) -> Result<Draft> {
    Ok(plan_by(connection, id, base, places, false)?.0)
}

/// The plan for files that the person named. They may be of any type, and it is true if other files or programs may
/// need one of them where it is.
pub fn plan_asked(
    connection: &Connection,
    id: i64,
    base: i64,
    places: &[Place],
) -> Result<(Draft, bool)> {
    plan_by(connection, id, base, places, true)
}

fn plan_by(
    connection: &Connection,
    id: i64,
    base: i64,
    places: &[Place],
    asked: bool,
) -> Result<(Draft, bool)> {
    let mut needed = false;
    if places.is_empty() || places.len() > PLACES {
        return Err(Error::invalid("Choose which files to move."));
    }
    let base = organise::folder(connection, base)?;
    let mut taken: HashMap<String, HashSet<String>> = HashMap::new();
    let mut seen = HashSet::new();
    let (mut items, mut moves) = (Vec::new(), Vec::new());
    for place in places {
        let found = connection
            .prepare_cached(
                "SELECT f.name, f.ext, f.size, f.modified_ns, f.file_id, f.os_attributes, d.rel_path
                 FROM files f JOIN directories d ON d.id = f.dir_id
                 WHERE f.id = ?1 AND d.root_id = ?2 AND f.missing_ns IS NULL
                     AND f.name_raw IS NULL AND d.rel_raw IS NULL",
            )?
            .query_row((place.file, base.root_id), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get::<_, u32>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .optional()?;
        let Some((name, extension, size, modified_ns, file_id, attributes, from)) = found else {
            return Err(Error::new(
                ErrorCode::NotFound,
                "A file is no longer listed, or it is in another of your folders.",
            ));
        };
        let below = if base.relative.is_empty() {
            Some(from.as_str())
        } else {
            from.strip_prefix(&base.relative)
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
                .map(|rest| rest.trim_start_matches('/'))
        };
        let Some(below) = below else {
            return Err(Error::invalid(
                "The files must be in the folder that is organised.",
            ));
        };
        if !seen.insert(place.file) {
            return Err(Error::invalid("A file can have only one new place."));
        }
        let folder = place.folder.as_deref().unwrap_or(below);
        let wanted = place.name.as_deref().unwrap_or(&name);
        if folder == below && wanted == name {
            continue;
        }
        let same_type = wanted
            .rsplit_once('.')
            .is_some_and(|(stem, end)| !stem.is_empty() && end.to_lowercase() == extension);
        let named_well = place.folder.as_deref().is_none_or(|folder| {
            folder.is_empty() || folder.split('/').all(neofile_rules::is_name)
        }) && place
            .name
            .as_deref()
            .is_none_or(|name| neofile_rules::is_name(name) && same_type);
        let problem = if !named_well {
            Some("bad_name")
        } else if platform::is_cloud_only(attributes) {
            Some("cloud_only")
        } else if !organise::may_move(&extension) && !asked {
            Some("keeps_place")
        } else {
            None
        };
        needed |= problem.is_none() && !organise::may_move(&extension);
        let (mut new_name, mut renamed) = (wanted.to_owned(), false);
        if problem.is_none() {
            if !taken.contains_key(folder) {
                let names = names_below(&base.at, folder)?;
                taken.insert(folder.to_owned(), names);
            }
            let names = taken.get_mut(folder).expect("it was just made");
            while !names.insert(platform::compare_key(&new_name)) {
                renamed = true;
                new_name = organise::next_name(wanted, &new_name);
            }
        }
        items.push(PlanItem {
            number: items.len() as i64,
            name: name.clone(),
            folder: below.to_owned(),
            new_folder: folder.to_owned(),
            new_name: new_name.clone(),
            renamed,
            problem: problem.map(str::to_owned),
        });
        let to = match folder {
            "" => base.relative.clone(),
            folder => organise::join(&base.relative, folder),
        };
        moves.push(Move {
            from: organise::join(&from, &name),
            to: organise::join(&to, &new_name),
            size,
            modified_ns,
            file_id,
        });
    }
    let draft = Draft {
        shown: Plan {
            id,
            folder: platform::display_folder(&base.root, &base.relative),
            by: SortBy::Suggested,
            items,
            more: false,
        },
        root: base.root,
        volume: base.volume,
        moves,
    };
    Ok((draft, needed))
}

/// Every name in a folder that may not exist yet. No folder on the way may be a link.
fn names_below(base: &Path, folder: &str) -> Result<HashSet<String>> {
    let mut at = base.to_path_buf();
    let mut names = organise::names_in(&at)?;
    for part in folder.split('/').filter(|part| !part.is_empty()) {
        at.push(part);
        names = organise::names_in(&at)?;
    }
    Ok(names)
}
