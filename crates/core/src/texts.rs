//! The text inside documents: reading it in the background, searching it and showing it.
//!
//! This crate never parses a document. A [`DocumentReader`] does, in a process of its own, and is given a
//! file that was checked and opened here for reading only. What comes back is stored as plain text with
//! its place, and is only ever shown as plain text.

use crate::archive;
use crate::code;
use crate::copies::Peek;
use crate::db;
use crate::error::{Error, ErrorCode, Result};
use crate::extract::Unpacked;
use crate::jobs::Background;
use crate::meaning;
use crate::pieces;
use crate::platform;
use crate::policy::InsideRules;
use crate::search::{self, Binds};
use crate::settings;
use crate::similar;
use crate::tables::TablePart;
use crate::transcript;
use crate::types::{
    ArchiveItem, ContentHit, DocumentText, KnownWord, Page, Passage, PassageRow, Place, PlaceKind,
    SearchQuery, TextPage, TextPart, TextSummary,
};
use neofile_name_match::Misspelt;
use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params_from_iter,
};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};

/// Text kept for one document. The rest is left out and the document is marked as partial.
const MAX_TEXT: usize = 8 * 1024 * 1024;
const MAX_LABEL: usize = 300;
/// Passages given to a preview at once, and the most text in them.
const PREVIEW: i64 = 200;
const PREVIEW_TEXT: usize = 256 * 1024;
const MAX_WORDS: usize = 10;
/// Letters shown before and after the first match.
const BEFORE: usize = 50;
const AFTER: usize = 170;
/// Put around a match by SQLite. Stored text never holds control characters.
const START: char = '\u{2}';
const END: char = '\u{3}';

/// Reads the text out of one document at a time. The app supplies it; without one, nothing about document
/// text is offered. Tests supply a simple one.
pub trait DocumentReader: Send + Sync {
    /// Raised when files with a name like this should be read again.
    fn version(&self, name: &str) -> i64;
    /// Whether text is read from files with this name.
    fn reads(&self, name: &str) -> bool;
    /// Whether pages that are only pictures can be read too.
    fn reads_scans(&self) -> bool {
        false
    }
    /// Whether a file with this name is a photo or another picture whose text can be read.
    fn reads_picture(&self, _name: &str) -> bool {
        false
    }
    /// Hands over the passages in reading order. Must stop soon after `cancel` is set. The answer says
    /// whether all of the text was handed over, or why the document could not be read: a fixed word.
    /// Pages that are only pictures, and photos, are read in these `languages`. Without any, such pages are
    /// left out, and photos are not asked for.
    fn read(
        &self,
        file: &File,
        name: &str,
        languages: &[String],
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> std::result::Result<bool, &'static str>;
    /// The most memory in bytes that each program it starts may use from now on, or none to leave it to the
    /// reader. A document that needs more is not read, or only in part.
    fn limit_memory(&self, _bytes: Option<u64>) {}
    /// Nothing more to read for now.
    fn rest(&self) {}
    /// Whether the contents of files with this name can be listed.
    fn lists(&self, _name: &str) -> bool {
        false
    }
    /// Whether they can be unpacked as well.
    fn unpacks(&self, name: &str) -> bool {
        self.lists(name)
    }
    /// Hands over what an archive says is inside it and unpacks nothing. Answers as `read` does. Can be
    /// asked while a document is read.
    fn list(
        &self,
        _name: &str,
        _file: &File,
        _cancel: &AtomicBool,
        _sink: &mut dyn FnMut(ArchiveItem),
    ) -> std::result::Result<bool, &'static str> {
        Err(NOT_AVAILABLE)
    }
    /// Unpacks the items of an archive with these numbers, from 0, which hold `bytes` together, and hands
    /// over what comes of them.
    fn unpack(
        &self,
        _file: &File,
        _numbers: &[usize],
        _bytes: u64,
        _cancel: &AtomicBool,
        _sink: &mut dyn FnMut(Unpacked),
    ) -> std::result::Result<(), &'static str> {
        Err(NOT_AVAILABLE)
    }
    /// Whether a small picture can be made of files with this name.
    fn has_picture(&self, _name: &str) -> bool {
        false
    }
    /// A small JPEG picture of a photo or of the first page of a document, with this many pixels on its longest
    /// side. None when nothing could be drawn. Can be asked while a document is read.
    fn picture(
        &self,
        _file: &File,
        _name: &str,
        _side: u32,
    ) -> std::result::Result<Option<Vec<u8>>, &'static str> {
        Err(NOT_AVAILABLE)
    }
    /// Whether files with this name are music, recordings or videos.
    fn is_recording(&self, _name: &str) -> bool {
        false
    }
    /// Whether tables can be found in files with this name.
    fn has_tables(&self, _name: &str) -> bool {
        false
    }
    /// Hands over every table of a document in order, each followed by its rows. Answers as `read` does. Can
    /// be asked while a document is read.
    fn tables(
        &self,
        _file: &File,
        _name: &str,
        _cancel: &AtomicBool,
        _sink: &mut dyn FnMut(TablePart),
    ) -> std::result::Result<bool, &'static str> {
        Err(NOT_AVAILABLE)
    }
}

/// The reader itself cannot be used, which says nothing about a document.
pub const NOT_AVAILABLE: &str = "not_available";
/// Stopped on request, so nothing is known about the document.
pub const CANCELLED: &str = "cancelled";
/// The program that read the document stopped, perhaps because it needed more memory than allowed.
const CRASHED: &str = "crashed";
/// Older than every version of a reader.
pub(crate) const READ_AGAIN: i64 = -1;
/// Reasons that may be over at the next try, so they are not remembered.
const PASSING: &[&str] = &[
    "changed",
    "in_use",
    "permission_denied",
    "unreadable",
    "root_unavailable",
    "root_replaced",
    "cloud_only",
];

const PLACED: &str =
    "files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id";

/// Files that could be read, with the version of the reader that did so, if any.
fn readable() -> String {
    format!(
        "SELECT f.id, f.name, t.reader FROM {PLACED} LEFT JOIN documents t ON t.file_id = f.id
         WHERE f.missing_ns IS NULL AND f.size > 0 AND f.os_attributes & {} = 0
             AND r.status <> 'unavailable'
         ORDER BY f.modified_ns DESC",
        platform::CLOUD_ONLY
    )
}

/// Whether the text of a file was not looked at yet, or with an older reader.
fn is_unread(row: &Row, reader: &dyn DocumentReader, photos: bool) -> rusqlite::Result<bool> {
    let name = row.get_ref(1)?.as_str().unwrap_or_default();
    let read_with: Option<i64> = row.get(2)?;
    Ok((reader.reads(name) || photos && reader.reads_picture(name))
        && read_with.is_none_or(|version| version < reader.version(name)))
}

pub fn anything_to_read(connection: &Connection, reader: &dyn DocumentReader) -> Result<bool> {
    if similar::any_without(connection)?
        || pieces::any_without(connection)?
        || code::any_without(connection)?
    {
        return Ok(true);
    }
    let photos = !settings::photo_languages(connection)?.is_empty();
    let mut select = connection.prepare(&readable())?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        if is_unread(row, reader, photos)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn run(job: &Background, reader: &dyn DocumentReader) {
    job.run(|| read_all(job, reader));
    reader.rest();
}

/// Newest files first, because they are the most likely to be looked for. Each document is stored as soon
/// as it was read, so a job that was stopped goes on where it was.
fn read_all(job: &Background, reader: &dyn DocumentReader) -> Result<bool> {
    let connection = db::connect(&job.index)?;
    if !similar::add_missing(&connection, || job.control.may_continue())? {
        return Ok(false);
    }
    loop {
        let chosen = || -> Result<_> {
            Ok((
                settings::scan_languages(&connection)?,
                settings::photo_languages(&connection)?,
                settings::memory_limit(&connection)?,
            ))
        };
        let before = chosen()?;
        if !read_listed(job, reader, &connection)? {
            return Ok(false);
        }
        // Changed on the way, so some documents may have to be read once more.
        if before == chosen()? {
            // After reading, so that they do not hold up the search in text.
            if !pieces::add_missing(&connection, || job.control.may_continue())? {
                return Ok(false);
            }
            return code::add_missing(&connection, || job.control.may_continue());
        }
    }
}

fn read_listed(
    job: &Background,
    reader: &dyn DocumentReader,
    connection: &Connection,
) -> Result<bool> {
    let photos = !settings::photo_languages(connection)?.is_empty();
    let mut files: Vec<(i64, String)> = Vec::new();
    let mut select = connection.prepare(&readable())?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        if is_unread(row, reader, photos)? {
            files.push((row.get(0)?, row.get(1)?));
        }
    }
    drop(rows);
    let control = &job.control;
    control.total.store(
        control.files.load(Ordering::Relaxed) + files.len() as i64,
        Ordering::Relaxed,
    );
    for (id, name) in files {
        // Gone since the list was made.
        let Some(place) = Peek::load(connection, id)? else {
            continue;
        };
        let picture = reader.reads_picture(&name);
        // Switched off since the list was made.
        if picture && settings::photo_languages(connection)?.is_empty() {
            control.files.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        // A long scan can take minutes, so a pause does not wait for its end. It is read again afterwards.
        let (chosen, found, passages) = loop {
            let pauses = control.pauses.load(Ordering::Relaxed);
            if !control.may_continue() {
                return Ok(false);
            }
            let chosen = Chosen {
                languages: settings::scan_languages(connection)?,
                memory: settings::memory_limit(connection)?,
            };
            reader.limit_memory(chosen.memory);
            let rules = InsideRules::load(connection, id)?;
            let (found, passages) = read_one(job, reader, &place, &name, &chosen.languages, &rules);
            let paused = control.pauses.load(Ordering::Relaxed) > pauses;
            if found != Err(CANCELLED) || !paused || control.stop.load(Ordering::Acquire) {
                break (chosen, found, passages);
            }
        };
        if control.stop.load(Ordering::Acquire) {
            return Ok(false);
        }
        if found == Err(NOT_AVAILABLE) {
            return Err(Error::new(
                ErrorCode::Unavailable,
                "The part of Neofile that reads documents could not start.",
            ));
        }
        if let Err(reason) = found {
            job.note(connection, &place.shown_path(), reason)?;
        }
        let depends = Depends {
            languages: picture || depends(found, &passages),
            memory: matches!(found, Ok(false) | Err(CRASHED)),
        };
        if !matches!(found, Err(reason) if PASSING.contains(&reason))
            && !store(
                connection,
                id,
                &place,
                reader.version(&name),
                (&chosen, depends),
                found,
                &passages,
            )?
        {
            return Ok(false);
        }
        control.files.fetch_add(1, Ordering::Relaxed);
        control.bytes.fetch_add(place.size(), Ordering::Relaxed);
        job.give_way();
    }
    Ok(true)
}

/// The settings that a document was read with.
struct Chosen {
    languages: Vec<String>,
    memory: Option<u64>,
}

/// Which of them could have given another text.
struct Depends {
    languages: bool,
    memory: bool,
}

/// Whether all of the text is there, or why there is none.
type Found = std::result::Result<bool, &'static str>;

/// The index is free while a document is read.
fn read_one(
    job: &Background,
    reader: &dyn DocumentReader,
    place: &Peek,
    name: &str,
    languages: &[String],
    rules: &InsideRules,
) -> (Found, Vec<Passage>) {
    let file = match place.open() {
        Ok(file) => file,
        Err(reason) => return (Err(reason), Vec::new()),
    };
    let mut passages = Vec::new();
    let mut room = MAX_TEXT;
    let mut full = false;
    let mut keep = |passage: Passage| {
        if passage
            .place
            .inside
            .as_deref()
            .is_some_and(|name| rules.skips(name))
        {
            return;
        }
        let mut text = clean(&passage.text);
        if text.len() > room {
            text.truncate(text.floor_char_boundary(room));
            full = true;
        }
        room -= text.len();
        if !text.trim().is_empty() {
            let mut place = passage.place;
            place.label = place.label.map(|label| {
                let label = clean(&label).replace(char::is_whitespace, " ");
                label.chars().take(MAX_LABEL).collect()
            });
            place.inside = place.inside.map(|name| {
                let parts: Vec<_> = archive::parts(&name).map(archive::clean).collect();
                parts.join("/")
            });
            // Reading a picture is hard work, so the mode counts here too.
            if place.confidence.is_some() {
                job.control.stop_if_held();
                if let Some(rest) = job.control.pace.rest() {
                    std::thread::sleep(rest);
                    job.control.pace.rested();
                }
            }
            passages.push(Passage { place, text });
        }
    };
    let found = reader.read(&file, name, languages, &job.control.interrupt, &mut keep);
    match found {
        // What was read may be a mix of two versions.
        Ok(_) if !place.unchanged(&file) => (Err("changed"), Vec::new()),
        Ok(complete) => (Ok(complete && !full), passages),
        Err(reason) => (Err(reason), Vec::new()),
    }
}

/// Without control characters, which mean nothing in text and could hide something.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .collect()
}

/// Replaces what is known about the document's text. `chosen` is what it was read with.
/// False when text is no longer wanted.
fn store(
    connection: &Connection,
    file: i64,
    place: &Peek,
    version: i64,
    (chosen, depends): (&Chosen, Depends),
    found: Found,
    passages: &[Passage],
) -> Result<bool> {
    let print = similar::print(
        // A ZIP is not a version of a document in it.
        passages
            .iter()
            .filter(|passage| passage.place.inside.is_none())
            .map(|passage| passage.text.as_str()),
    );
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    // The person may have switched it off while this document was being read.
    if !settings::is_on(&transaction, settings::CONTENTS)? {
        return Ok(false);
    }
    // Read with an older choice: kept for now, and read again if that can matter.
    let old = depends.languages && chosen.languages != settings::scan_languages(&transaction)?
        || depends.memory && chosen.memory != settings::memory_limit(&transaction)?;
    let version = if old { READ_AGAIN } else { version };
    let transcript = transcript::take(&transaction, file, place)?;
    transaction.execute("DELETE FROM documents WHERE file_id = ?1", [file])?;
    let added = transaction.execute(
        "INSERT INTO documents (file_id, problem, partial, reader)
         SELECT id, ?4, ?5, ?6 FROM files
         WHERE id = ?1 AND size = ?2 AND modified_ns IS ?3 AND missing_ns IS NULL",
        (
            file,
            place.size(),
            place.modified_ns(),
            found.err(),
            found == Ok(false),
            version,
        ),
    )?;
    if added > 0 {
        let mut insert = transaction.prepare_cached(
            "INSERT INTO passages (file_id, kind, number, label, confidence, inside, text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for Passage { place, text } in passages {
            insert.execute((
                file,
                place.kind.as_str(),
                place.number,
                &place.label,
                place.confidence,
                &place.inside,
                text,
            ))?;
        }
        similar::store(&transaction, file, &print)?;
        transcript::put_back(&transaction, file, transcript)?;
        pieces::store(&transaction, file)?;
    }
    transaction.commit()?;
    Ok(true)
}

/// Whether another choice of languages for scanned pages could give another text.
fn depends(found: Found, passages: &[Passage]) -> bool {
    found == Ok(false)
        || passages
            .iter()
            .any(|passage| passage.place.confidence.is_some())
}

/// After another choice of languages, documents with scanned pages or missing text are read once more.
/// So are photos, even those in which nothing was found. Until then the text found before stays.
pub fn read_scans_again(
    transaction: &Connection,
    reader: Option<&dyn DocumentReader>,
) -> Result<()> {
    if let Some(reader) = reader {
        let mut mark =
            transaction.prepare("UPDATE documents SET reader = ?1 WHERE file_id = ?2")?;
        let mut select = transaction.prepare(
            "SELECT f.id, f.name FROM documents t JOIN files f ON f.id = t.file_id WHERE t.problem IS NULL",
        )?;
        let known: Vec<(i64, String)> = select
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (file, _) in known.iter().filter(|(_, name)| reader.reads_picture(name)) {
            mark.execute((READ_AGAIN, file))?;
        }
    }
    transaction.execute(
        "UPDATE documents SET reader = ?1 WHERE problem IS NULL AND (partial OR EXISTS (
             SELECT 1 FROM passages p WHERE p.file_id = documents.file_id AND p.confidence IS NOT NULL))",
        [READ_AGAIN],
    )?;
    Ok(())
}

/// With more memory allowed, documents that could not be read, or only in part, may work.
pub fn read_short_again(transaction: &Connection) -> Result<()> {
    transaction.execute(
        "UPDATE documents SET reader = ?1 WHERE partial OR problem = ?2",
        (READ_AGAIN, CRASHED),
    )?;
    Ok(())
}

/// Removes all document text. Much faster than row by row.
pub fn forget_all(transaction: &Connection) -> Result<()> {
    meaning::forget_all(transaction)?;
    pieces::forget_all(transaction)?;
    let trigger: String = transaction.query_row(
        "SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = 'passages_ad'",
        [],
        |row| row.get(0),
    )?;
    code::forget_all(transaction)?;
    transaction.execute_batch(&format!(
        "DROP TRIGGER passages_ad;
         DELETE FROM passages;
         INSERT INTO passages_fts(passages_fts) VALUES ('delete-all');
         DELETE FROM documents;
         {trigger};"
    ))?;
    Ok(())
}

pub fn summary(connection: &Connection, scans: bool) -> Result<TextSummary> {
    Ok(connection.query_row(
        "SELECT count(*) FILTER (WHERE problem IS NULL),
                count(*) FILTER (WHERE problem IS NULL AND partial),
                count(*) FILTER (WHERE problem IS NOT NULL) FROM documents",
        [],
        |row| {
            Ok(TextSummary {
                read: row.get(0)?,
                partial: row.get(1)?,
                problems: row.get(2)?,
                scans,
            })
        },
    )?)
}

pub fn state_of(connection: &Connection, file: i64) -> Result<Option<DocumentText>> {
    Ok(connection
        .prepare_cached("SELECT problem, partial FROM documents WHERE file_id = ?1")?
        .query_row([file], |row| {
            Ok(DocumentText {
                problem: row.get(0)?,
                partial: row.get(1)?,
            })
        })
        .optional()?)
}

/// What was typed, in SQLite's own search language. Words in quotation marks must follow each other. All
/// of it must be in the same passage. The last word may be unfinished. `None` when there is no word in it.
pub fn expression(typed: &str) -> Result<Option<String>> {
    let typed = typed.replace(char::is_control, " ");
    let mut phrases: Vec<(String, bool)> = Vec::new();
    for (at, part) in typed.split('"').enumerate() {
        let quoted = at % 2 == 1;
        if quoted {
            phrases.push((part.to_owned(), true));
        } else {
            phrases.extend(part.split_whitespace().map(|word| (word.to_owned(), false)));
        }
    }
    phrases.retain(|(phrase, _)| phrase.contains(char::is_alphanumeric));
    if phrases.len() > MAX_WORDS {
        return Err(Error::invalid("Search for fewer words."));
    }
    let unfinished = typed.ends_with(char::is_alphanumeric)
        && phrases
            .last()
            .is_some_and(|(phrase, _)| phrase.chars().count() >= 3);
    let mut text: Vec<String> = phrases
        .iter()
        .map(|(phrase, _)| format!("\"{phrase}\""))
        .collect();
    if unfinished && let Some(last) = text.last_mut() {
        last.push('*');
    }
    Ok((!text.is_empty()).then(|| text.join(" AND ")))
}

/// An expression of several words, as one phrase.
fn together(expression: &str) -> Option<String> {
    expression
        .contains("\" AND \"")
        .then(|| expression.replace("\" AND \"", " "))
}

const HIGHLIGHT: &str = "SELECT highlight(passages_fts, 0, char(2), char(3)) FROM passages_fts
     WHERE passages_fts MATCH ?1 AND rowid = ?2";

/// How much each word of a question says, and what was probably meant by those that no document has.
pub fn known_words(connection: &Connection, words: &[String]) -> Result<Vec<KnownWord>> {
    let passages: i64 = connection
        .prepare_cached("SELECT ifnull(max(id), 0) FROM passages")?
        .query_row([], |row| row.get(0))?;
    let mut count = connection.prepare_cached(
        "SELECT ifnull(sum(doc), 0) FROM temp.passage_words WHERE term >= ?1 AND term < ?1 || char(1114111)",
    )?;
    let mut meant = probably_meant(connection, words)?;
    words
        .iter()
        .map(|word| {
            let found: i64 = count.query_row([word.to_lowercase()], |row| row.get(0))?;
            let at = meant.iter().position(|(other, _)| other == word);
            Ok(KnownWord {
                word: word.clone(),
                weight: (1.0 + passages as f32 / (1.0 + found as f32)).ln(),
                meant: at.map_or_else(Vec::new, |at| meant.swap_remove(at).1),
            })
        })
        .collect()
}

/// Each word that no document has, with up to two that were probably meant, the likeliest first.
pub fn probably_meant(
    connection: &Connection,
    words: &[String],
) -> Result<Vec<(String, Vec<String>)>> {
    const MEANT: usize = 2;
    let mut is_known = connection.prepare_cached(
        "SELECT 1 FROM temp.passage_words WHERE term >= ?1 AND term < ?1 || char(1114111) LIMIT 1",
    )?;
    let mut unknown = Vec::new();
    for word in words {
        if let Some(misspelt) = Misspelt::new(word)
            && !is_known.exists([word.to_lowercase()])?
        {
            unknown.push((word, misspelt, Vec::<(u32, i64, String)>::new()));
        }
    }
    if unknown.is_empty() {
        return Ok(Vec::new());
    }
    let mut all = connection.prepare_cached("SELECT term, doc FROM temp.passage_words")?;
    let mut rows = all.query([])?;
    while let Some(row) = rows.next()? {
        let term = row.get_ref(0)?.as_str().unwrap_or_default();
        for (_, misspelt, found) in &mut unknown {
            if let Some(score) = misspelt.score(term) {
                found.push((score, row.get(1)?, term.to_owned()));
            }
        }
    }
    Ok(unknown
        .into_iter()
        .map(|(word, _, mut found)| {
            // Of two that are equally near, the more usual word.
            found.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then_with(|| a.2.cmp(&b.2)));
            let meant = found.into_iter().take(MEANT).map(|(_, _, term)| term);
            (word.clone(), meant.collect())
        })
        .collect())
}

/// Every place where the text was found, the best first. The order chosen for files does not apply.
///
/// After those come places where the words are only together in a cleaned piece: one was split at the end of a line, or
/// they are in neighbouring passages.
pub fn search(connection: &Connection, query: &SearchQuery) -> Result<Page<ContentHit>> {
    search::check(query)?;
    let (limit, start) = search::window(query)?;
    let Some(expression) = expression(&query.text)? else {
        return Ok(Page {
            items: Vec::new(),
            next_cursor: None,
        });
    };
    let mut binds = Binds::default();
    let wanted = binds.text(expression.as_str());
    let conditions = search::filters(connection, query, &mut binds)?.join(" AND ");
    let (take, skip) = (
        binds.number(i64::from(limit) + 1),
        binds.number(i64::from(start)),
    );
    // Words that stand together, as they were typed, before words that are only in the same passage.
    let together = together(&expression).map_or_else(String::new, |phrase| {
        let phrase = binds.text(phrase);
        format!("h.id NOT IN (SELECT rowid FROM passages_fts WHERE passages_fts MATCH {phrase}),")
    });
    let sql = format!(
        "WITH hits AS MATERIALIZED (
             SELECT rowid AS id, rank AS score FROM passages_fts WHERE passages_fts MATCH {wanted})
         SELECT p.id, p.file_id, p.kind, p.number, p.label, p.confidence, p.inside
         FROM hits h JOIN passages p ON p.id = h.id JOIN files f ON f.id = p.file_id
         WHERE {conditions} ORDER BY {together} h.score, p.id LIMIT {take} OFFSET {skip}"
    );
    // Every step sees the same moment, even while documents are being read.
    let moment = connection.unchecked_transaction()?;
    let mut found = moment
        .prepare_cached(&sql)?
        .query_map(params_from_iter(binds.0), |row| {
            Ok((row.get(0)?, row.get(1)?, read_place(row, 2)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, i64, Place)>>>()?;
    let more = found.len() > limit as usize;
    found.truncate(limit as usize);
    let mut file = moment.prepare_cached(search::ONE_FILE)?;
    let mut highlight = moment.prepare_cached(HIGHLIGHT)?;
    let mut items = found
        .into_iter()
        .map(|(id, file_id, mut place)| {
            let marked: String = highlight.query_row((&expression, id), |row| row.get(0))?;
            if place.kind == PlaceKind::Lines {
                let before = marked.split(START).next().unwrap_or_default();
                let lines = before.matches('\n').count() as i64;
                place.number = place.number.map(|first| first + lines);
            }
            Ok(ContentHit {
                id,
                file: file.query_row([file_id], search::read_row)?,
                place,
                snippet: snippet(&marked),
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut more = more;
    if !more {
        let before = if items.is_empty() && start > 0 {
            let mut binds = Binds::default();
            let wanted = binds.text(expression.as_str());
            let conditions = search::filters(&moment, query, &mut binds)?.join(" AND ");
            moment
                .prepare_cached(&format!(
                    "SELECT count(*) FROM passages_fts h JOIN passages p ON p.id = h.rowid
                     JOIN files f ON f.id = p.file_id
                     WHERE passages_fts MATCH {wanted} AND {conditions}"
                ))?
                .query_row(params_from_iter(binds.0), |row| row.get(0))?
        } else {
            i64::from(start) + items.len() as i64
        };
        let room = limit as usize - items.len();
        let skip = (i64::from(start) - before).max(0);
        let mut others = in_pieces(&moment, &expression, query, room as i64 + 1, skip)?;
        more = others.len() > room;
        others.truncate(room);
        items.extend(others);
    }
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + limit).to_string()),
    })
}

/// Places that no single passage shows. Each passage is listed once.
fn in_pieces(
    connection: &Connection,
    expression: &str,
    query: &SearchQuery,
    take: i64,
    skip: i64,
) -> Result<Vec<ContentHit>> {
    let in_text = format!("{{text}} : ({expression})");
    let mut binds = Binds::default();
    let (wanted, plain) = (binds.text(in_text.as_str()), binds.text(expression));
    let conditions = search::filters(connection, query, &mut binds)?.join(" AND ");
    let (take, skip) = (binds.number(take), binds.number(skip));
    let found = connection
        .prepare_cached(&format!(
            "WITH hits AS MATERIALIZED (
                 SELECT rowid AS id, rank AS score FROM pieces_fts WHERE pieces_fts MATCH {wanted})
             SELECT s.id, s.file_id, s.first, s.number, min(h.score)
             FROM hits h JOIN pieces s ON s.id = h.id JOIN files f ON f.id = s.file_id
             WHERE {conditions} AND NOT EXISTS (
                 SELECT 1 FROM passages_fts
                 WHERE passages_fts MATCH {plain} AND rowid BETWEEN s.first AND s.last)
             GROUP BY s.first ORDER BY min(h.score), s.id LIMIT {take} OFFSET {skip}"
        ))?
        .query_map(params_from_iter(binds.0), |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<Vec<(i64, i64, i64, Option<i64>)>>>()?;
    let mut highlight = connection.prepare_cached(
        "SELECT highlight(pieces_fts, 0, char(2), char(3)) FROM pieces_fts
         WHERE pieces_fts MATCH ?1 AND rowid = ?2",
    )?;
    found
        .into_iter()
        .map(|(piece, file, first, number)| {
            let marked: String = highlight.query_row((&in_text, piece), |row| row.get(0))?;
            Ok(ContentHit {
                id: first,
                file: connection
                    .prepare_cached(search::ONE_FILE)?
                    .query_row([file], search::read_row)?,
                place: place_of(connection, first, number)?,
                snippet: snippet(&marked),
            })
        })
        .collect()
}

/// The place of a passage, with the number that a piece of it begins at.
pub(crate) fn place_of(
    connection: &Connection,
    passage: i64,
    number: Option<i64>,
) -> Result<Place> {
    let place = connection
        .prepare_cached(
            "SELECT kind, number, label, confidence, inside FROM passages WHERE id = ?1",
        )?
        .query_row([passage], |row| read_place(row, 0))?;
    Ok(Place {
        number: number.or(place.number),
        ..place
    })
}

pub fn read_place(row: &Row<'_>, at: usize) -> rusqlite::Result<Place> {
    Ok(Place {
        kind: PlaceKind::parse(row.get_ref(at)?.as_str().unwrap_or_default()),
        number: row.get(at + 1)?,
        label: row.get(at + 2)?,
        confidence: row.get(at + 3)?,
        inside: row.get(at + 4)?,
    })
}

/// Splits text at the marks that SQLite put around the matches.
fn parts(marked: &str) -> Vec<TextPart> {
    let mut parts = Vec::new();
    let mut hit = false;
    for (at, piece) in marked.split([START, END]).enumerate() {
        if at > 0 {
            hit = !hit;
        }
        if !piece.is_empty() {
            parts.push(TextPart {
                text: piece.to_owned(),
                hit,
            });
        }
    }
    parts
}

/// The words around the first match, on one line.
fn snippet(marked: &str) -> Vec<TextPart> {
    let text = marked.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = text.find(START).unwrap_or(0);
    let from = text[..first]
        .char_indices()
        .rev()
        .nth(BEFORE)
        .map_or(0, |(at, _)| {
            // Not in the middle of a word, unless the word is very long.
            text[at..first].find(' ').map_or(at, |space| at + space + 1)
        });
    let to = text[first..]
        .char_indices()
        .nth(AFTER)
        .map_or(text.len(), |(at, _)| {
            let end = first + at;
            text[first..end]
                .rfind(' ')
                .map_or(end, |space| first + space)
        });
    let mut parts = parts(&text[from..to]);
    let dots = |text: &str| TextPart {
        text: text.to_owned(),
        hit: false,
    };
    if from > 0 {
        parts.insert(0, dots("…"));
    }
    if to < text.len() {
        parts.push(dots("…"));
    }
    parts
}

/// Part of a document's text: from the passage `at`, or the part that ends just before it. `None` starts
/// at the beginning.
pub fn read(
    connection: &Connection,
    file: i64,
    typed: &str,
    at: Option<i64>,
    backwards: bool,
) -> Result<TextPage> {
    let moment = connection.unchecked_transaction()?;
    let wanted = expression(typed)?;
    let (compare, order) = if backwards {
        ("<", "DESC")
    } else {
        (">=", "ASC")
    };
    let mut select = moment.prepare_cached(&format!(
        "SELECT id, kind, number, label, confidence, inside, text FROM passages
         WHERE file_id = ?1 AND id {compare} ?2 ORDER BY id {order} LIMIT ?3"
    ))?;
    let mut highlight = moment.prepare_cached(HIGHLIGHT)?;
    let mut rows = select.query((file, at.unwrap_or(0), PREVIEW))?;
    let mut items = Vec::new();
    let mut length = 0;
    while let Some(row) = rows.next()?
        && length < PREVIEW_TEXT
    {
        let id = row.get(0)?;
        let marked: Option<String> = match &wanted {
            Some(wanted) => highlight
                .query_row((wanted, id), |row| row.get(0))
                .optional()?,
            None => None,
        };
        let text = match marked {
            Some(marked) => marked,
            None => row.get(6)?,
        };
        length += text.len();
        items.push(PassageRow {
            id,
            place: read_place(row, 1)?,
            text: parts(&text),
        });
    }
    if backwards {
        items.reverse();
    }
    let exists = |compare: &str, id: Option<i64>| -> Result<bool> {
        Ok(moment
            .prepare_cached(&format!(
                "SELECT EXISTS (SELECT 1 FROM passages WHERE file_id = ?1 AND id {compare} ?2)"
            ))?
            .query_row((file, id), |row| row.get(0))?)
    };
    Ok(TextPage {
        has_earlier: exists("<", items.first().map(|item| item.id))?,
        has_later: exists(">", items.last().map(|item| item.id))?,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(typed: &str) -> String {
        expression(typed).unwrap().unwrap_or_default()
    }

    #[test]
    fn typed_text_never_becomes_search_syntax() {
        assert_eq!(wanted("annual rent "), r#""annual" AND "rent""#);
        assert_eq!(wanted("annual rent"), r#""annual" AND "rent"*"#);
        assert_eq!(
            wanted(r#""annual rent" 2025 "#),
            r#""annual rent" AND "2025""#
        );
        assert_eq!(wanted(r#""annual re"#), r#""annual re"*"#);
        assert_eq!(
            wanted("a OR b* NOT (c) "),
            r#""a" AND "OR" AND "b*" AND "NOT" AND "(c)""#
        );
        assert_eq!(wanted(r#" - "" * "#), "");
        assert!(expression(&"word ".repeat(11)).is_err());
    }

    #[test]
    fn a_snippet_shows_the_match_with_whole_words_around_it() {
        let text = format!(
            "{}the \u{2}renewal\u{3} date\nis {}",
            "before ".repeat(30),
            "after ".repeat(60)
        );
        let parts = snippet(&text);
        assert_eq!(parts[0].text, "…");
        assert!(parts[1].text.starts_with("before ") && parts[1].text.ends_with("the "));
        assert_eq!((parts[2].text.as_str(), parts[2].hit), ("renewal", true));
        assert!(parts[3].text.starts_with(" date is after") && parts[3].text.ends_with("after"));
        assert_eq!(parts.last().unwrap().text, "…");
        assert_eq!(snippet("\u{2}one\u{3}").len(), 1);
        assert!(!snippet(&format!("{}\u{2}é\u{3}", "é".repeat(400))).is_empty());
    }
}
