//! Finds files by name and folder. Everything typed is passed as a bound value, never as SQL.

use crate::copies;
use crate::error::{Error, Result};
use crate::groups;
use crate::opening;
use crate::platform;
use crate::settings;
use crate::texts;
use crate::types::{FileDetails, FileRow, Page, SearchQuery, Sort};
use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};

const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 500;
const MAX_TEXT: usize = 256;
const MAX_WORDS: usize = 10;
const MAX_EXTENSIONS: usize = 100;
/// The name index works on groups of three letters, so shorter words are looked up another way.
const INDEXED_LETTERS: usize = 3;

/// Adds the SQL functions that searching needs. Call once for each connection that searches.
pub fn prepare(connection: &Connection) -> Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    // contains_text(text, lower-case word)
    connection.create_scalar_function("contains_text", 2, flags, |context: &mut Context<'_>| {
        let text = context.get_raw(0).as_str().unwrap_or_default();
        let word = context.get_raw(1).as_str().unwrap_or_default();
        Ok(contains(text, word))
    })?;
    // name_rank(name, lower-case search text): 0 is the best match
    connection.create_scalar_function("name_rank", 2, flags, |context: &mut Context<'_>| {
        let name = context.get_raw(0).as_str().unwrap_or_default();
        let text = context.get_raw(1).as_str().unwrap_or_default();
        // Names in plain letters need no lower-case copy, which counts when thousands match.
        Ok(if name.is_ascii() && text.is_ascii() {
            rank_ascii(name, text)
        } else {
            rank(&name.to_lowercase(), text)
        })
    })?;
    Ok(())
}

/// `word` is already lower case.
fn contains(text: &str, word: &str) -> bool {
    if text.is_ascii() && word.is_ascii() {
        let (text, word) = (text.as_bytes(), word.as_bytes());
        return word.is_empty()
            || text
                .windows(word.len())
                .any(|part| part.eq_ignore_ascii_case(word));
    }
    text.to_lowercase().contains(word)
}

fn rank(name: &str, text: &str) -> i64 {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if name == text || stem == text {
        0
    } else if name.starts_with(text) {
        1
    } else if name.contains(text) {
        2
    } else {
        3
    }
}

fn rank_ascii(name: &str, text: &str) -> i64 {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if name.eq_ignore_ascii_case(text) || stem.eq_ignore_ascii_case(text) {
        0
    } else if name
        .get(..text.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(text))
    {
        1
    } else if contains(name, text) {
        2
    } else {
        3
    }
}

/// Accents written as separate characters do not count as letters in the name index.
fn letters(word: &str) -> usize {
    word.chars()
        .filter(|letter| !('\u{300}'..='\u{36f}').contains(letter))
        .count()
}

/// Values for a statement, numbered in the order they are added.
#[derive(Default)]
pub struct Binds(pub Vec<Value>);

impl Binds {
    pub fn text(&mut self, value: impl Into<String>) -> String {
        self.add(Value::Text(value.into()))
    }

    pub fn number(&mut self, value: i64) -> String {
        self.add(Value::Integer(value))
    }

    fn add(&mut self, value: Value) -> String {
        self.0.push(value);
        format!("?{}", self.0.len())
    }
}

/// The conditions on `files f` for everything in the query except its text.
pub fn filters(
    connection: &Connection,
    query: &SearchQuery,
    binds: &mut Binds,
) -> Result<Vec<String>> {
    let mut conditions = vec!["f.missing_ns IS NULL".to_owned()];
    if !settings::is_on(connection, settings::INCLUDE_OFFLINE)? {
        conditions.push(
            "f.dir_id IN (SELECT d.id FROM directories d JOIN scan_roots r ON r.id = d.root_id
                WHERE r.status <> 'unavailable')"
                .to_owned(),
        );
    }
    if let Some(root) = query.root_id {
        conditions.push(format!(
            "f.dir_id IN (SELECT id FROM directories WHERE root_id = {})",
            binds.number(root)
        ));
    }
    if !query.extensions.is_empty() {
        let list: Vec<String> = query
            .extensions
            .iter()
            .map(|extension| binds.text(extension.to_lowercase()))
            .collect();
        conditions.push(format!("f.ext IN ({})", list.join(", ")));
    }
    let mut compare = |column: &str, operator: &str, value: Option<i64>| {
        if let Some(value) = value {
            conditions.push(format!("{column} {operator} {}", binds.number(value)));
        }
    };
    compare("f.size", ">=", query.min_size);
    compare("f.size", "<=", query.max_size);
    let to_ns = |ms: i64| ms.saturating_mul(1_000_000);
    compare("f.modified_ns", ">=", query.modified_after_ms.map(to_ns));
    // The whole of the last millisecond counts.
    let end = query
        .modified_before_ms
        .map(|ms| to_ns(ms).saturating_add(999_999));
    compare("f.modified_ns", "<=", end);
    Ok(conditions)
}

/// How many results to give and where they start.
pub fn window(query: &SearchQuery) -> Result<(u32, u32)> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let start = match &query.cursor {
        Some(cursor) => cursor
            .parse()
            .map_err(|_| Error::invalid("The next page could not be found. Search again."))?,
        None => 0,
    };
    Ok((limit, start))
}

pub fn check(query: &SearchQuery) -> Result<()> {
    if query.text.chars().count() > MAX_TEXT {
        return Err(Error::invalid("Search for something shorter."));
    }
    if query.extensions.len() > MAX_EXTENSIONS
        || query.extensions.iter().any(|extension| {
            extension.is_empty() || extension.len() > 64 || extension.contains('.')
        })
    {
        return Err(Error::invalid("The file type filter is not valid."));
    }
    let backwards =
        |from: Option<i64>, to: Option<i64>| matches!((from, to), (Some(a), Some(b)) if a > b);
    if query.min_size.is_some_and(|size| size < 0)
        || query.max_size.is_some_and(|size| size < 0)
        || backwards(query.min_size, query.max_size)
    {
        return Err(Error::invalid("The size filter is not valid."));
    }
    if backwards(query.modified_after_ms, query.modified_before_ms) {
        return Err(Error::invalid("The date filter is not valid."));
    }
    Ok(())
}

pub const ONE_FILE: &str =
    "SELECT f.id, f.name, r.path, d.rel_path, f.ext, f.size, f.modified_ns, f.os_attributes,
            r.status = 'unavailable', f.created_ns
     FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
     WHERE f.id = ?1 AND f.missing_ns IS NULL";

pub fn details(connection: &Connection, file: i64) -> Result<Option<FileDetails>> {
    let mut select = connection.prepare_cached(ONE_FILE)?;
    let found = select.query_row([file], |row| {
        let file = read_row(row)?;
        Ok(FileDetails {
            created_ms: row.get::<_, Option<i64>>(9)?.map(to_ms),
            openable: opening::is_openable(&file.name),
            copies: 0,
            text: None,
            archive: false,
            tables: false,
            recording: false,
            groups: Vec::new(),
            bookmarked: false,
            note: None,
            file,
        })
    });
    let Some(mut details) = found.optional()? else {
        return Ok(None);
    };
    details.copies = copies::count_others(connection, file)?;
    details.text = texts::state_of(connection, file)?;
    details.groups = groups::of_file(connection, file)?;
    (details.bookmarked, details.note) = groups::marks_of(connection, file)?;
    Ok(Some(details))
}

fn to_ms(ns: i64) -> i64 {
    ns.div_euclid(1_000_000)
}

pub fn search(connection: &Connection, query: &SearchQuery) -> Result<Page<FileRow>> {
    check(query)?;
    let (limit, start) = window(query)?;

    if start == 0
        && let Some(items) = short_word(connection, query, limit)?
    {
        return Ok(first_page(items, limit));
    }

    let mut binds = Binds::default();
    let (words, conditions) = conditions(connection, query, &mut binds)?;

    let direction = if query.descending { "DESC" } else { "ASC" };
    // Sorted by an indexed column alone, the first page needs no sorting at all.
    let order = match query.sort {
        Sort::Relevance if !words.is_empty() => {
            let whole = binds.text(words.join(" "));
            format!("name_rank(f.name, {whole}) {direction}, f.name COLLATE NOCASE {direction}")
        }
        Sort::Relevance | Sort::Name => format!("f.name COLLATE NOCASE {direction}"),
        Sort::Size => format!("f.size {direction}"),
        // Files without a date go last either way, which SQLite already does when descending.
        Sort::Modified if query.descending => "f.modified_ns DESC".to_owned(),
        Sort::Modified => "f.modified_ns ASC NULLS LAST".to_owned(),
    };
    let (take, skip) = (
        binds.number(i64::from(limit) + 1),
        binds.number(i64::from(start)),
    );
    // Finds the IDs first, so that sorting many matches does not carry every column along.
    let sql = format!(
        "SELECT f.id FROM files f WHERE {}
         ORDER BY {order}, f.id {direction} LIMIT {take} OFFSET {skip}",
        conditions.join(" AND ")
    );
    // Both steps see the same moment, even while a scan is writing.
    let moment = connection.unchecked_transaction()?;
    let ids = moment
        .prepare_cached(&sql)?
        .query_map(params_from_iter(binds.0), |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let mut details = moment.prepare_cached(ONE_FILE)?;
    let mut items = ids
        .iter()
        .map(|id| details.query_row([id], read_row))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + limit).to_string()),
    })
}

/// The lower-case words that are searched for, and what a file must fulfil.
fn conditions(
    connection: &Connection,
    query: &SearchQuery,
    binds: &mut Binds,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut conditions = Vec::new();
    let text = query.text.replace(char::is_control, " ").to_lowercase();
    let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    if words.len() > MAX_WORDS {
        return Err(Error::invalid("Search for fewer words."));
    }
    // Each word may be in the name, in the folder path or, from three letters on, in the note.
    for word in &words {
        let plain = binds.text(word.as_str());
        let in_name = if letters(word) >= INDEXED_LETTERS {
            let quoted = binds.text(format!("\"{}\"", word.replace('"', "\"\"")));
            format!(
                "f.id IN (SELECT rowid FROM files_fts WHERE files_fts MATCH {quoted})
                 OR f.id IN (SELECT file_id FROM marked_files
                             WHERE file_id IS NOT NULL AND contains_text(note, {plain}))"
            )
        } else {
            format!("contains_text(f.name, {plain})")
        };
        // People type the separator their system shows.
        let folder = binds.text(word.replace('\\', "/"));
        conditions.push(format!(
            "({in_name} OR f.dir_id IN
                (SELECT id FROM directories WHERE contains_text(rel_path, {folder})))"
        ));
    }

    conditions.extend(filters(connection, query, binds)?);
    Ok((words, conditions))
}

/// How many files `search` would find, without loading them.
pub fn count(connection: &Connection, query: &SearchQuery) -> Result<i64> {
    check(query)?;
    let mut binds = Binds::default();
    let (_, conditions) = conditions(connection, query, &mut binds)?;
    let sql = format!(
        "SELECT count(*) FROM files f WHERE {}",
        conditions.join(" AND ")
    );
    let count = connection
        .prepare_cached(&sql)?
        .query_row(params_from_iter(binds.0), |row| row.get(0))?;
    Ok(count)
}

fn first_page(mut items: Vec<FileRow>, limit: u32) -> Page<FileRow> {
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    Page {
        items,
        next_cursor: more.then(|| limit.to_string()),
    }
}

/// The first page for one or two plain letters without filters, which is what a search begins with.
/// Gives the same rows in the same order as the general way, best matches first, but walks the sorted
/// names and stops as soon as the page is full. `None` when the general way is needed.
fn short_word(
    connection: &Connection,
    query: &SearchQuery,
    limit: u32,
) -> Result<Option<Vec<FileRow>>> {
    let word = query.text.trim().to_lowercase();
    let plain = !word.is_empty()
        && word.len() < INDEXED_LETTERS
        && word.bytes().all(|letter| letter.is_ascii_graphic());
    let unfiltered = SearchQuery {
        text: query.text.clone(),
        limit: query.limit,
        ..SearchQuery::default()
    };
    if !plain || *query != unfiltered {
        return Ok(None);
    }
    let shown = if settings::is_on(connection, settings::INCLUDE_OFFLINE)? {
        "f.missing_ns IS NULL"
    } else {
        "f.missing_ns IS NULL
         AND f.dir_id IN (SELECT d.id FROM directories d JOIN scan_roots r ON r.id = d.root_id
                          WHERE r.status <> 'unavailable')"
    };
    // Every name that starts with the word sorts before this.
    let mut end = word.clone().into_bytes();
    if let Some(last) = end.last_mut() {
        *last += 1;
    }
    let end = String::from_utf8_lossy(&end).into_owned();
    let folder = word.replace('\\', "/");
    let steps = [
        format!(
            "SELECT f.id FROM files f INDEXED BY files_name_nocase
             WHERE f.name COLLATE NOCASE >= ?1 AND f.name COLLATE NOCASE < ?2
                 AND name_rank(f.name, ?1) < 2 AND {shown}
             ORDER BY name_rank(f.name, ?1), f.name COLLATE NOCASE, f.id LIMIT ?4"
        ),
        format!(
            "SELECT f.id FROM files f INDEXED BY files_name_nocase
             WHERE name_rank(f.name, ?1) = 2 AND {shown}
             ORDER BY f.name COLLATE NOCASE, f.id LIMIT ?4"
        ),
        format!(
            "SELECT f.id FROM files f
             WHERE f.dir_id IN (SELECT id FROM directories WHERE contains_text(rel_path, ?3))
                 AND name_rank(f.name, ?1) = 3 AND {shown}
             ORDER BY f.name COLLATE NOCASE, f.id LIMIT ?4"
        ),
    ];
    let wanted = limit as usize + 1;
    let moment = connection.unchecked_transaction()?;
    let mut ids: Vec<i64> = Vec::new();
    for sql in steps {
        if ids.len() < wanted {
            let mut select = moment.prepare_cached(&sql)?;
            // Each statement must be given only the values it names.
            let mut bind = |at: usize, value: Value| {
                if at <= select.parameter_count() {
                    select.raw_bind_parameter(at, value)
                } else {
                    Ok(())
                }
            };
            bind(1, Value::Text(word.clone()))?;
            bind(2, Value::Text(end.clone()))?;
            bind(3, Value::Text(folder.clone()))?;
            bind(4, Value::Integer((wanted - ids.len()) as i64))?;
            let mut rows = select.raw_query();
            while let Some(row) = rows.next()? {
                ids.push(row.get(0)?);
            }
        }
    }
    let mut details = moment.prepare_cached(ONE_FILE)?;
    let items = ids
        .iter()
        .map(|id| details.query_row([id], read_row))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(items))
}

pub fn read_row(row: &Row<'_>) -> rusqlite::Result<FileRow> {
    let (root, relative): (String, String) = (row.get(2)?, row.get(3)?);
    Ok(FileRow {
        id: row.get(0)?,
        name: row.get(1)?,
        display_folder: platform::display_folder(&root, &relative),
        extension: row.get(4)?,
        size: row.get(5)?,
        modified_ms: row.get::<_, Option<i64>>(6)?.map(to_ms),
        cloud_only: platform::is_cloud_only(row.get(7)?),
        missing: row.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_match_whatever_their_case() {
        assert!(contains("Budget 2025.XLSX", "xls"));
        assert!(contains("RÉSUMÉ.txt", "é"));
        assert!(!contains("notes.txt", "z"));
    }

    #[test]
    fn better_matches_rank_first() {
        let ranks =
            ["plan.txt", "planner.txt", "my plan.txt", "other.txt"].map(|name| rank(name, "plan"));
        assert_eq!(ranks, [0, 1, 2, 3]);
        let ascii =
            ["Plan.txt", "PLANNER.txt", "My Plan.txt", "p"].map(|name| rank_ascii(name, "plan"));
        assert_eq!(ascii, [0, 1, 2, 3]);
    }
}
