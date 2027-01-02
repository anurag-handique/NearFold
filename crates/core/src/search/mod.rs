//! Finds files by name and folder. Everything typed is passed as a bound value, never as SQL.

use crate::copies;
use crate::error::{Error, Result};
use crate::groups;
use crate::opening;
use crate::platform;
use crate::settings;
use crate::texts;
use crate::types::{Days, FileDetails, FileRow, GroupBy, Page, SearchQuery, Sort};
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
    // name_rank(name, lower-case search text): 0 is the best match, see `rank`
    connection.create_scalar_function("name_rank", 2, flags, |context: &mut Context<'_>| {
        let name = context.get_raw(0).as_str().unwrap_or_default();
        let text = context.get_raw(1).as_str().unwrap_or_default();
        Ok(rank(name, text))
    })?;
    // ends_with(text, lower-case end)
    connection.create_scalar_function("ends_with", 2, flags, |context: &mut Context<'_>| {
        let text = context.get_raw(0).as_str().unwrap_or_default();
        let end = context.get_raw(1).as_str().unwrap_or_default();
        Ok(text.to_lowercase().ends_with(end))
    })?;
    // has_word(text, word as typed, match case, whole words)
    connection.create_scalar_function("has_word", 4, flags, |context: &mut Context<'_>| {
        let text = context.get_raw(0).as_str().unwrap_or_default();
        let word = context.get_raw(1).as_str().unwrap_or_default();
        Ok(has_word(text, word, context.get(2)?, context.get(3)?))
    })?;
    Ok(())
}

/// Lets a connection look through every word of the documents, to recognise one that is misspelt. It is only a view
/// of the index, but it has to be made, which a connection for reading alone cannot do.
pub fn prepare_words(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS temp.passage_words USING fts5vocab('main', 'passages_fts', 'row')",
    )?;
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

/// The stricter look for a word, by the two choices in Settings. A word ends where letters and digits end, so
/// "art" is a word of "art_2.png".
fn has_word(text: &str, word: &str, match_case: bool, whole: bool) -> bool {
    let (lower_text, lower_word);
    let (text, word) = if match_case {
        (text, word)
    } else {
        (lower_text, lower_word) = (text.to_lowercase(), word.to_lowercase());
        (lower_text.as_str(), lower_word.as_str())
    };
    let alone = |at: usize| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        // The marks of Hindi vowels are no letters by themselves, but they belong to one.
        let goes_on = |letter: Option<char>| {
            letter.is_some_and(|letter| {
                letter.is_alphanumeric() || ('\u{900}'..='\u{963}').contains(&letter)
            })
        };
        !goes_on(before) && !goes_on(after)
    };
    !word.is_empty() && text.match_indices(word).any(|(at, _)| !whole || alone(at))
}

/// How well a name fits what was typed, which is in small letters. 0 is best:
///
/// 0. the whole name, or all of it before its type
/// 1. the beginning of the name
/// 2. the beginning of a word in it
/// 3. somewhere in it
/// 4. every word somewhere in the name, in any order
///
/// Each word that is only in the folder or the note makes it one worse.
fn rank(name: &str, text: &str) -> i64 {
    // Names in plain letters need no copy, which counts when thousands match.
    if name.is_ascii() && text.is_ascii() && !text.contains(['.', ' ', '_', '-']) {
        return rank_word(name.as_bytes(), text.as_bytes());
    }
    let lower = name.to_lowercase();
    // One or two letters are looked for as they are, accents and all.
    if letters(text) < INDEXED_LETTERS {
        return rank_word(lower.as_bytes(), text.as_bytes());
    }
    if lower == text || lower.rsplit_once('.').is_some_and(|(stem, _)| stem == text) {
        return 0;
    }
    // "annual_report.pdf" and "Résumé" are also found by "annual report" and "resume".
    let (name, text) = (
        neofile_name_match::plain_name(name),
        neofile_name_match::plain_name(text),
    );
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return if contains(&lower, &text) { 3 } else { 5 };
    }
    let text = words.join(" ");
    let whole = rank_word(name.as_bytes(), text.as_bytes());
    if whole <= 3 {
        return whole;
    }
    4 + words.iter().filter(|word| !name.contains(**word)).count() as i64
}

fn rank_word(name: &[u8], text: &[u8]) -> i64 {
    let stem = name
        .iter()
        .rposition(|&letter| letter == b'.')
        .unwrap_or(name.len());
    if name.eq_ignore_ascii_case(text) || name[..stem].eq_ignore_ascii_case(text) {
        return 0;
    }
    let mut best = 5;
    for (at, part) in name.windows(text.len().max(1)).enumerate() {
        if part.eq_ignore_ascii_case(text) {
            if at == 0 {
                return 1;
            }
            let (before, first) = (name[at - 1], name[at]);
            let begins = !before.is_ascii_alphanumeric() && before.is_ascii()
                || before.is_ascii_lowercase() && first.is_ascii_uppercase()
                || before.is_ascii_digit() != first.is_ascii_digit();
            if begins {
                return 2;
            }
            best = 3;
        }
    }
    best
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
    if !query.folder_ids.is_empty() {
        let list: Vec<String> = query
            .folder_ids
            .iter()
            .map(|folder| binds.number(*folder))
            .collect();
        conditions.push(format!(
            "f.dir_id IN (SELECT d.id FROM directories top
                 JOIN directories d ON d.root_id = top.root_id
                     AND (d.id = top.id OR top.rel_path = ''
                          OR substr(d.rel_path, 1, length(top.rel_path) + 1) = top.rel_path || '/')
                 WHERE top.id IN ({}))",
            list.join(", ")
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
        || query.folder_ids.len() > MAX_EXTENSIONS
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
    let group = group_order(connection, query.group, &mut binds)?;
    let (take, skip) = (
        binds.number(i64::from(limit) + 1),
        binds.number(i64::from(start)),
    );
    // Finds the IDs first, so that sorting many matches does not carry every column along.
    let sql = format!(
        "SELECT f.id FROM files f WHERE {}
         ORDER BY {group}{order}, f.id {direction} LIMIT {take} OFFSET {skip}",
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

/// Puts the files of one group next to each other. Ends with a comma when there is anything.
fn group_order(connection: &Connection, group: GroupBy, binds: &mut Binds) -> Result<String> {
    Ok(match group {
        GroupBy::None => String::new(),
        GroupBy::Type => "f.ext, ".into(),
        GroupBy::Folder => "(SELECT r.path FROM directories d JOIN scan_roots r ON r.id = d.root_id
                 WHERE d.id = f.dir_id) COLLATE NOCASE,
             (SELECT d.rel_path FROM directories d WHERE d.id = f.dir_id) COLLATE NOCASE, f.dir_id, "
            .into(),
        GroupBy::Date => {
            let mut steps = String::from("CASE WHEN f.modified_ns IS NULL THEN 9");
            let starts = [
                Days::Past(1),
                Days::Yesterday,
                Days::Past(7),
                Days::Past(30),
                Days::ThisYear,
            ];
            for (at, days) in starts.into_iter().enumerate() {
                let (start, _) = between(connection, days)?;
                let start = binds.number(start.unwrap_or(0).saturating_mul(1_000_000));
                steps.push_str(&format!(" WHEN f.modified_ns >= {start} THEN {at}"));
            }
            steps + " ELSE 8 END, "
        }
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
    // A path that was pasted whole can have spaces in it. "Copy as path" in Windows puts it in quotation marks.
    let path = text.trim().trim_matches('"');
    let whole_path = path.contains(['/', '\\'])
        && (path.starts_with(['/', '\\']) || path.get(1..2) == Some(":"));
    let words: Vec<String> = if whole_path {
        vec![path.to_owned()]
    } else {
        text.split_whitespace().map(str::to_owned).collect()
    };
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
        // "app/main.rs" is a file in a folder that ends so.
        let in_both = match word.replace('\\', "/").rsplit_once('/') {
            Some((above, name)) if !above.is_empty() && !name.is_empty() => {
                let above = binds.text(above);
                let begins = binds.text(name);
                format!(
                    "OR (contains_text(substr(f.name, 1, length({begins})), {begins}) AND f.dir_id IN
                        (SELECT d.id FROM directories d JOIN scan_roots r ON r.id = d.root_id
                         WHERE ends_with(replace(r.path, '\\', '/') || '/' || d.rel_path, {above})))"
                )
            }
            _ => String::new(),
        };
        conditions.push(format!(
            "({in_name} OR f.dir_id IN
                (SELECT id FROM directories WHERE contains_text(rel_path, {folder})) {in_both})"
        ));
    }

    if (query.match_case || query.whole_words) && !whole_path {
        let (case, whole) = (i64::from(query.match_case), i64::from(query.whole_words));
        for word in query.text.split_whitespace() {
            let typed = binds.text(word.replace('\\', "/"));
            conditions.push(format!(
                "(has_word(f.name, {typed}, {case}, {whole}) OR f.dir_id IN
                    (SELECT id FROM directories WHERE has_word(rel_path, {typed}, {case}, {whole}))
                  OR f.id IN (SELECT file_id FROM marked_files
                              WHERE file_id IS NOT NULL AND has_word(note, {typed}, {case}, {whole})))"
            ));
        }
    }
    conditions.extend(filters(connection, query, binds)?);
    Ok((words, conditions))
}

/// Names that are nearly what was asked for, the best first: spoken, misspelt or written in another way. It reads
/// every name, so it is for when [`search`] finds nothing. The other filters still hold.
pub fn close_names(connection: &Connection, query: &SearchQuery) -> Result<Vec<FileRow>> {
    check(query)?;
    let (limit, _) = window(query)?;
    let Some(wanted) = neofile_name_match::Wanted::new(&query.text) else {
        return Ok(Vec::new());
    };
    let mut binds = Binds::default();
    let conditions = filters(connection, query, &mut binds)?;
    let sql = format!(
        "SELECT f.id, f.name FROM files f WHERE {}",
        conditions.join(" AND ")
    );
    let moment = connection.unchecked_transaction()?;
    let mut found: Vec<(u32, i64)> = Vec::new();
    {
        let mut select = moment.prepare_cached(&sql)?;
        let mut rows = select.query(params_from_iter(binds.0))?;
        while let Some(row) = rows.next()? {
            let name = row.get_ref(1)?.as_str().unwrap_or_default();
            if let Some(score) = wanted.score(name) {
                found.push((score, row.get(0)?));
            }
        }
    }
    found.sort_by_key(|&(score, id)| (std::cmp::Reverse(score), id));
    // Next to a sure match, doubtful ones only distract.
    let sure = found
        .first()
        .map_or(0, |(best, _)| best.saturating_sub(250));
    let mut details = moment.prepare_cached(ONE_FILE)?;
    found
        .iter()
        .take(limit as usize)
        .take_while(|(score, _)| *score >= sure)
        .map(|(_, id)| Ok(details.query_row([id], read_row)?))
        .collect()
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

/// How many files `search` would find, and how much space they use.
pub fn measure(connection: &Connection, query: &SearchQuery) -> Result<(i64, i64)> {
    check(query)?;
    let mut binds = Binds::default();
    let (_, conditions) = conditions(connection, query, &mut binds)?;
    let sql = format!(
        "SELECT count(*), coalesce(sum(f.size), 0) FROM files f WHERE {}",
        conditions.join(" AND ")
    );
    Ok(connection
        .prepare_cached(&sql)?
        .query_row(params_from_iter(binds.0), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?)
}

pub fn local_now(connection: &Connection) -> Result<[i64; 6]> {
    let text: String = connection.query_row(
        "SELECT strftime('%w %Y %m %d %H %M', 'now', 'localtime')",
        [],
        |row| row.get(0),
    )?;
    let mut now = [0; 6];
    for (place, part) in now.iter_mut().zip(text.split(' ')) {
        *place = part.parse().unwrap_or_default();
    }
    Ok(now)
}

/// The first and the last millisecond of a time.
pub fn between(connection: &Connection, days: Days) -> Result<(Option<i64>, Option<i64>)> {
    let at = |start: &str, steps: &[String]| -> Result<i64> {
        let mut sql = format!("SELECT unixepoch('{start}'");
        for step in steps {
            sql.push_str(&format!(", '{step}'"));
        }
        sql.push_str(", 'utc') * 1000");
        Ok(connection.query_row(&sql, [], |row| row.get(0))?)
    };
    let now = |steps: &[&str]| {
        let steps: Vec<String> = ["localtime"]
            .iter()
            .chain(steps)
            .map(|step| (*step).to_owned())
            .collect();
        at("now", &steps)
    };
    let year = |year: i32| at(&format!("{year:04}-01-01"), &[]);
    Ok(match days {
        Days::Past(days) => {
            let back = format!("-{} days", days.saturating_sub(1));
            (Some(now(&["start of day", &back])?), None)
        }
        Days::Yesterday => (
            Some(now(&["start of day", "-1 days"])?),
            Some(now(&["start of day"])? - 1),
        ),
        Days::ThisMonth => (Some(now(&["start of month"])?), None),
        Days::LastMonth => (
            Some(now(&["start of month", "-1 months"])?),
            Some(now(&["start of month"])? - 1),
        ),
        Days::ThisYear => (Some(now(&["start of year"])?), None),
        Days::LastYear => (
            Some(now(&["start of year", "-1 years"])?),
            Some(now(&["start of year"])? - 1),
        ),
        Days::Years(from, to) => (
            from.map(year).transpose()?,
            to.map(|last| Ok::<_, Error>(year(last + 1)? - 1))
                .transpose()?,
        ),
    })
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
            "SELECT f.id FROM files f INDEXED BY files_name_nocase
             WHERE name_rank(f.name, ?1) = 3 AND {shown}
             ORDER BY f.name COLLATE NOCASE, f.id LIMIT ?4"
        ),
        format!(
            "SELECT f.id FROM files f
             WHERE f.dir_id IN (SELECT id FROM directories WHERE contains_text(rel_path, ?3))
                 AND name_rank(f.name, ?1) > 3 AND {shown}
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
        let ranks = |text: &str, names: &[&str]| -> Vec<i64> {
            names.iter().map(|name| rank(name, text)).collect()
        };
        let names = [
            "Plan.txt",
            "PLANNER.txt",
            "My Plan.txt",
            "HousePlan.txt",
            "airplane.txt",
            "p",
        ];
        assert_eq!(ranks("plan", &names), [0, 1, 2, 2, 3, 5]);
        let names = [
            "annual_report.pdf",
            "Annual Report 2024.pdf",
            "report, annual.pdf",
            "annual.pdf",
            "x",
        ];
        assert_eq!(ranks("annual report", &names), [0, 1, 4, 5, 6]);
        assert_eq!(
            ranks("resume", &["Résumé.docx", "Mein Résumé.docx"]),
            [0, 2]
        );
        assert_eq!(
            ranks(
                "किराया",
                &["किराया.pdf", "किराया रसीद.pdf", "नया किराया.pdf"]
            ),
            [0, 1, 2]
        );
        assert_eq!(ranks(".", &["a.txt", "a"]), [3, 5]);
    }
}
