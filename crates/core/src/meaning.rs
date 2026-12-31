//! Search by meaning: vectors for the text that is already in the index, and finding the closest ones.
//!
//! This crate runs no model. The app supplies a [`MeaningModel`], which gets plain text and hands back lists
//! of numbers. Everything here is off until the person switches it on, and works on the stored text only: no
//! file is opened. A vector can give away what a text was about, so it is kept and deleted like the text.

use crate::db;
use crate::error::{Error, ErrorCode, Result};
use crate::jobs::Background;
use crate::search::{self, Binds};
use crate::settings;
use crate::texts::{CANCELLED, NOT_AVAILABLE, read_place};
use crate::types::{ContentHit, FoundText, MeaningSummary, Page, PlaceKind, SearchQuery, TextPart};
use nearfold_vector_search::{self as vectors, MAX_RESULTS, Vectors};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params_from_iter};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// Bytes of text in one part. Well below what a search model reads at once, in most languages.
const PART: usize = 1000;
/// Hindi and many other scripts need three bytes for a letter, and more pieces of words for each.
const PART_LETTERS: usize = 700;
/// Parts given to the model at once. Few, so that a search or a pause does not wait long.
const AT_ONCE: usize = 4;
/// Results of one search. Further down, the order says little.
const RESULTS: usize = 50;
/// Letters of a result that are shown.
const SNIPPET: usize = 220;
/// The model reads less than it was given.
pub const TOO_LONG: &str = "too_long";
/// A text is not split further than this.
const SMALLEST: usize = 40;

type Answer<T> = std::result::Result<T, &'static str>;

/// Turns text into vectors: texts that mean nearly the same get vectors that point nearly the same way. The
/// app supplies it; without one, nothing about search by meaning is offered. It can be asked for a search
/// while it works on documents.
pub trait MeaningModel: Send + Sync {
    /// Exactly which model this is and how it is used, or `None` when there is no model file. Vectors of
    /// different models cannot be compared, so with another answer all of them are made again.
    fn name(&self) -> Option<String>;
    /// How many numbers a vector has.
    fn size(&self) -> usize;
    /// How alike a text and a search must be, from 0 to 1, to be worth showing.
    fn least(&self) -> f32;
    /// A vector for each text, in the same order. [`TOO_LONG`] when one of them is longer than the model
    /// reads. Must stop soon after `cancel` is set.
    fn read(&self, texts: &[String], cancel: &AtomicBool) -> Answer<Vec<Vec<f32>>>;
    /// A vector for what the person is looking for.
    fn search(&self, text: &str, cancel: &AtomicBool) -> Answer<Vec<f32>>;
    /// Nothing more to do for now.
    fn rest(&self) {}
}

fn broken(error: vectors::Error) -> Error {
    match error {
        vectors::Error::Cancelled => Error::new(ErrorCode::Unavailable, "The search was stopped."),
        vectors::Error::Damaged => Error::damaged(),
        vectors::Error::Busy => Error::new(
            ErrorCode::Unavailable,
            "The index is busy. Try again in a moment.",
        ),
        vectors::Error::DiskFull => Error::new(
            ErrorCode::Unavailable,
            "There is no space left on the disk.",
        ),
        _ => Error::new(
            ErrorCode::Internal,
            "Search by meaning did not work. Switch it off and on again in Settings.",
        ),
    }
}

/// Every connection to the index needs this, because deleting a document deletes its vectors.
pub fn register(connection: &Connection) -> Result<()> {
    vectors::register(connection).map_err(broken)
}

/// Makes the tables for vectors if they are not there. Those of another model are thrown away.
fn prepare(transaction: &Connection, name: &str, size: usize) -> Result<Vectors> {
    match Vectors::open(transaction, name, size) {
        Ok(known) => return Ok(known),
        Err(vectors::Error::NotCreated) => {}
        Err(vectors::Error::OtherModel) => forget_all(transaction)?,
        Err(error) => return Err(broken(error)),
    }
    let made = Vectors::create(transaction, name, size).map_err(broken)?;
    // In the same change as whatever deletes the part, also when that is a deleted file or folder. SQLite can
    // give the number of a deleted part to a new one.
    transaction.execute_batch(
        "CREATE TRIGGER passage_parts_ad AFTER DELETE ON passage_parts BEGIN
             DELETE FROM passage_vectors WHERE rowid = old.id;
         END;",
    )?;
    Ok(made)
}

/// Removes every vector. The text stays.
pub fn forget_all(transaction: &Connection) -> Result<()> {
    transaction.execute_batch(
        "DROP TRIGGER IF EXISTS passage_parts_ad;
         DELETE FROM passage_parts;",
    )?;
    Vectors::remove_all(transaction).map_err(broken)
}

/// Whether the person wants it and there is text to search.
fn is_wanted(connection: &Connection) -> Result<bool> {
    Ok(settings::is_on(connection, settings::MEANING)?
        && settings::is_on(connection, settings::CONTENTS)?)
}

/// Documents whose text is not covered by parts to its end. The passages of a document are stored in one go,
/// so their numbers follow each other and only grow.
const UNDONE: &str = "documents t WHERE t.problem IS NULL
     AND (SELECT max(p.id) FROM passages p WHERE p.file_id = t.file_id)
         > (SELECT ifnull(max(s.last), 0) FROM passage_parts s WHERE s.file_id = t.file_id)";

/// Whether a job should make vectors now.
pub fn anything_to_do(connection: &Connection, model: &dyn MeaningModel) -> Result<bool> {
    let Some(name) = model.name() else {
        return Ok(false);
    };
    if !is_wanted(connection)? {
        return Ok(false);
    }
    match Vectors::open(connection, &name, model.size()) {
        Ok(_) => Ok(connection.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {UNDONE})"),
            [],
            |row| row.get(0),
        )?),
        Err(vectors::Error::NotCreated | vectors::Error::OtherModel) => Ok(connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM passages)",
            [],
            |row| row.get(0),
        )?),
        Err(error) => Err(broken(error)),
    }
}

pub fn summary(connection: &Connection, model: &dyn MeaningModel) -> Result<MeaningSummary> {
    let ready = model.name();
    let usable = match &ready {
        Some(name) => Vectors::open(connection, name, model.size()).is_ok(),
        None => false,
    };
    let count = |from: &str| -> Result<i64> {
        Ok(
            connection.query_row(&format!("SELECT count(*) FROM {from}"), [], |row| {
                row.get(0)
            })?,
        )
    };
    let documents = count(
        "documents t WHERE t.problem IS NULL
         AND EXISTS (SELECT 1 FROM passages p WHERE p.file_id = t.file_id)",
    )?;
    Ok(MeaningSummary {
        on: is_wanted(connection)?,
        model: ready.is_some(),
        documents,
        ready: if usable {
            documents - count(UNDONE)?
        } else {
            0
        },
    })
}

/// Some neighbouring passages, or a piece of a long one.
#[derive(Clone, PartialEq, Eq)]
struct Part {
    first: i64,
    last: i64,
    start: usize,
    /// 0 for all of it.
    length: usize,
    text: String,
}

/// Rows, lines and paragraphs are often a few words, which mean little alone. A page or a slide is a unit.
fn may_join(kind: &str) -> bool {
    !matches!(PlaceKind::parse(kind), PlaceKind::Page | PlaceKind::Slide)
}

fn fits(text: &str) -> bool {
    text.len() <= PART || text.len() <= 3 * PART && text.chars().count() <= PART_LETTERS
}

/// Where the first part of a text ends: after a line, a sentence or a word if there is one near.
fn cut(text: &str) -> usize {
    if fits(text) {
        return text.len();
    }
    let mut most = text.floor_char_boundary(3 * PART);
    if let Some((at, _)) = text.char_indices().nth(PART_LETTERS) {
        most = most.min(at.max(text.floor_char_boundary(PART)));
    }
    let piece = &text[..most];
    let near = piece.ceil_char_boundary(most / 2);
    let after = |found: Option<usize>| {
        let at = near + found?;
        Some(at + piece[at..].chars().next()?.len_utf8())
    };
    let late = &piece[near..];
    after(late.rfind('\n'))
        .or_else(|| after(late.rfind(['.', '।', '?', '!'])))
        .or_else(|| after(late.rfind(char::is_whitespace)))
        .unwrap_or(most)
}

/// The next parts of a document: at least `AT_ONCE` if there are that many, and never half of a passage.
fn next_parts(connection: &Connection, file: i64) -> Result<Vec<Part>> {
    let mut select = connection.prepare_cached(
        "SELECT p.id, p.kind, p.text, p.inside FROM passages p
         WHERE p.file_id = ?1
             AND p.id > (SELECT ifnull(max(s.last), 0) FROM passage_parts s WHERE s.file_id = ?1)
         ORDER BY p.id",
    )?;
    let mut rows = select.query([file])?;
    let mut parts: Vec<Part> = Vec::new();
    let mut open = false;
    // In a ZIP, one part never holds text of two documents.
    let mut document: Option<String> = None;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let joins = may_join(row.get_ref(1)?.as_str().unwrap_or_default());
        let text: String = row.get(2)?;
        let inside: Option<String> = row.get(3)?;
        open &= inside == document;
        document = inside;
        if let Some(part) = parts.last_mut().filter(|_| open && joins)
            && part.text.len() + 1 + text.len() <= PART
        {
            part.last = id;
            part.text.push('\n');
            part.text.push_str(&text);
            continue;
        }
        if parts.len() >= AT_ONCE {
            break;
        }
        open = joins && fits(&text);
        let whole = fits(&text);
        let mut start = 0;
        while start < text.len() {
            let length = cut(&text[start..]);
            parts.push(Part {
                first: id,
                last: id,
                start,
                length: if whole { 0 } else { length },
                text: text[start..start + length].to_owned(),
            });
            start += length;
        }
    }
    Ok(parts)
}

/// What a document is about: its first line if that looks like a heading, or else the name of the file.
pub fn title(connection: &Connection, file: i64, name: &str) -> Result<String> {
    let first: Option<String> = connection
        .prepare_cached(
            "SELECT substr(text, 1, 400) FROM passages
             WHERE file_id = ?1 AND inside IS NULL AND kind NOT IN ('row', 'sheet') ORDER BY id LIMIT 1",
        )?
        .query_row([file], |row| row.get(0))
        .optional()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let heading = first.as_deref().and_then(|text| {
        let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
        let line = line.trim_start_matches('#').trim();
        let letters = line.chars().count();
        let is_sentence = line.ends_with(['.', '।', ',', ';']);
        ((3..=100).contains(&letters) && !is_sentence && line.contains(char::is_alphabetic))
            .then(|| line.to_owned())
    });
    Ok(heading.unwrap_or_else(|| stem.to_owned()))
}

pub fn run(job: &Background, model: &dyn MeaningModel) {
    job.run(|| make_all(job, model));
    model.rest();
}

fn not_available() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "The AI model for search by meaning could not start.",
    )
}

/// Newest files first, as for reading them. What is ready is stored at once, so a job that was stopped goes on
/// where it was.
fn make_all(job: &Background, model: &dyn MeaningModel) -> Result<bool> {
    let connection = db::connect(&job.index)?;
    let name = model.name().ok_or_else(not_available)?;
    let begin = || Transaction::new_unchecked(&connection, TransactionBehavior::Immediate);
    let transaction = begin()?;
    if !is_wanted(&transaction)? {
        return Ok(false);
    }
    prepare(&transaction, &name, model.size())?;
    transaction.commit()?;

    let files: Vec<(i64, String)> = connection
        .prepare(&format!(
            "SELECT f.id, f.name FROM files f WHERE f.id IN (SELECT t.file_id FROM {UNDONE})
             ORDER BY f.modified_ns DESC"
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let control = &job.control;
    control.total.store(files.len() as i64, Ordering::Relaxed);
    for (file, name_of_file) in files {
        loop {
            if !control.may_continue() {
                return Ok(false);
            }
            let title = title(&connection, file, &name_of_file)?;
            let parts = next_parts(&connection, file)?;
            if parts.is_empty() {
                break;
            }
            // The index is free while the model works.
            let made = match read_parts(model, &title, &parts, &control.interrupt) {
                Ok(made) => made,
                Err(CANCELLED) => continue,
                Err(_) => return Err(not_available()),
            };
            let transaction = begin()?;
            // The person may have switched it off, or taken another model, while it worked.
            if !is_wanted(&transaction)? {
                return Ok(false);
            }
            let vectors = match Vectors::open(&transaction, &name, model.size()) {
                Ok(vectors) => vectors,
                Err(vectors::Error::NotCreated | vectors::Error::OtherModel) => return Ok(false),
                Err(error) => return Err(broken(error)),
            };
            // Read again meanwhile, so the numbers of the passages may belong to other text.
            if next_parts(&transaction, file)? != parts {
                continue;
            }
            for (part, vector) in parts.iter().zip(made) {
                transaction
                    .prepare_cached(
                        "INSERT INTO passage_parts (file_id, first, last, start, length)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                    )?
                    .execute((
                        file,
                        part.first,
                        part.last,
                        part.start as i64,
                        part.length as i64,
                    ))?;
                if let Some(vector) = vector {
                    let id = transaction.last_insert_rowid();
                    vectors
                        .put(&transaction, &[(id, vector)], &|| false)
                        .map_err(broken)?;
                }
                let bytes = part.text.len() as i64;
                control.bytes.fetch_add(bytes, Ordering::Relaxed);
            }
            transaction.commit()?;
            job.give_way();
        }
        control.files.fetch_add(1, Ordering::Relaxed);
    }
    if let Ok(vectors) = Vectors::open(&connection, &name, model.size()) {
        let stop = || control.interrupt.load(Ordering::Relaxed);
        match vectors.tidy(&connection, &stop) {
            // Only a tidy-up, so the next job can do it as well.
            Ok(_) | Err(vectors::Error::Cancelled | vectors::Error::Busy) => {}
            Err(error) => return Err(broken(error)),
        }
    }
    Ok(true)
}

/// `None` for a part without any letter or digit, which means nothing.
fn read_parts(
    model: &dyn MeaningModel,
    title: &str,
    parts: &[Part],
    cancel: &AtomicBool,
) -> Answer<Vec<Option<Vec<f32>>>> {
    let meaningful = |part: &&Part| part.text.contains(char::is_alphanumeric);
    let texts: Vec<String> = parts
        .iter()
        .filter(meaningful)
        .map(|part| format!("{title}\n{}", part.text))
        .collect();
    let mut made = Vec::with_capacity(texts.len());
    for some in texts.chunks(AT_ONCE) {
        match model.read(some, cancel) {
            Ok(vectors) => made.extend(vectors),
            Err(TOO_LONG) => {
                for text in some {
                    made.push(read_long(model, text, cancel)?);
                }
            }
            Err(reason) => return Err(reason),
        }
    }
    if made.len() != texts.len() || made.iter().any(|vector| vector.len() != model.size()) {
        return Err(NOT_AVAILABLE);
    }
    let mut made = made.into_iter();
    Ok(parts
        .iter()
        .map(|part| meaningful(&part).then(|| made.next()).flatten())
        .collect())
}

/// A text with many digits or rare letters can be too long for the model all the same. The middle between the
/// vectors of its two halves then stands for it.
fn read_long(model: &dyn MeaningModel, text: &str, cancel: &AtomicBool) -> Answer<Vec<f32>> {
    match model.read(&[text.to_owned()], cancel) {
        Ok(mut vectors) => vectors.pop().ok_or(NOT_AVAILABLE),
        Err(TOO_LONG) if text.len() >= 2 * SMALLEST => {
            let (first, second) = text.split_at(text.floor_char_boundary(text.len() / 2));
            let halves = [first, second].map(|half| read_long(model, half, cancel));
            let [first, second] = halves;
            Ok(middle(&first?, &second?))
        }
        Err(reason) => Err(reason),
    }
}

fn middle(first: &[f32], second: &[f32]) -> Vec<f32> {
    let length = |vector: &[f32]| vector.iter().map(|one| one * one).sum::<f32>().sqrt();
    let (one, two) = (length(first), length(second));
    let sum: Vec<f32> = first
        .iter()
        .zip(second)
        .map(|(a, b)| a / one + b / two)
        .collect();
    // Exactly opposite, which would leave no direction at all.
    if length(&sum) > f32::EPSILON {
        sum
    } else {
        first.to_vec()
    }
}

/// A part that was found.
struct Found {
    part: i64,
    file: i64,
}

/// The closest parts that the filters let through. Empty as long as there are no vectors.
fn closest(
    connection: &Connection,
    model: &dyn MeaningModel,
    wanted: &[f32],
    query: &SearchQuery,
) -> Result<Vec<Found>> {
    let Some(name) = model.name() else {
        return Ok(Vec::new());
    };
    if !is_wanted(connection)? {
        return Ok(Vec::new());
    }
    let vectors = match Vectors::open(connection, &name, model.size()) {
        Ok(vectors) => vectors,
        Err(vectors::Error::NotCreated | vectors::Error::OtherModel) => return Ok(Vec::new()),
        Err(error) => return Err(broken(error)),
    };
    let hits = vectors
        .search(connection, wanted, MAX_RESULTS, &|| false)
        .map_err(broken)?;
    let mut binds = Binds::default();
    let conditions = search::filters(connection, query, &mut binds)?.join(" AND ");
    let near: Vec<i64> = hits
        .iter()
        .filter(|hit| hit.similarity >= model.least())
        .map(|hit| hit.id)
        .collect();
    let list = near
        .iter()
        .map(|id| binds.number(*id))
        .collect::<Vec<_>>()
        .join(",");
    let files: HashMap<i64, i64> = connection
        .prepare(&format!(
            "SELECT s.id, s.file_id FROM passage_parts s JOIN files f ON f.id = s.file_id
             WHERE s.id IN ({list}) AND {conditions}"
        ))?
        .query_map(params_from_iter(binds.0), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(near
        .into_iter()
        .filter_map(|part| {
            let file = *files.get(&part)?;
            Some(Found { part, file })
        })
        .collect())
}

/// The first passage of a part, and all of its text.
fn text_of(connection: &Connection, part: i64) -> Result<(i64, String)> {
    let (first, last, start, length): (i64, i64, i64, i64) = connection
        .prepare_cached("SELECT first, last, start, length FROM passage_parts WHERE id = ?1")?
        .query_row([part], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
    let texts: Vec<String> = connection
        .prepare_cached("SELECT text FROM passages WHERE id BETWEEN ?1 AND ?2 ORDER BY id")?
        .query_map((first, last), |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let text = texts.join("\n");
    if length == 0 {
        return Ok((first, text));
    }
    let end = usize::try_from(start + length).unwrap_or(0);
    let piece = usize::try_from(start)
        .ok()
        .and_then(|start| text.get(start..end))
        .unwrap_or_default();
    Ok((first, piece.to_owned()))
}

/// The vector for a search. The index is free meanwhile. `None` when there is nothing to look for.
pub fn vector_for(
    model: &dyn MeaningModel,
    text: &str,
    cancel: &AtomicBool,
) -> Result<Option<Vec<f32>>> {
    let text = text.replace(char::is_control, " ");
    let text = text.trim();
    if !text.contains(char::is_alphanumeric) {
        return Ok(None);
    }
    match model.search(text, cancel) {
        Ok(vector) if vector.len() == model.size() => Ok(Some(vector)),
        Err(TOO_LONG) => Err(Error::invalid("Search for fewer words.")),
        Err(CANCELLED) => Err(broken(vectors::Error::Cancelled)),
        _ => Err(not_available()),
    }
}

/// Places in documents that are close in meaning, the closest first.
pub fn search(
    connection: &Connection,
    model: &dyn MeaningModel,
    wanted: &[f32],
    query: &SearchQuery,
) -> Result<Page<ContentHit>> {
    search::check(query)?;
    let moment = connection.unchecked_transaction()?;
    let mut items = Vec::new();
    for found in closest(&moment, model, wanted, query)?
        .into_iter()
        .take(RESULTS)
    {
        let (id, text) = text_of(&moment, found.part)?;
        items.push(ContentHit {
            id,
            file: moment
                .prepare_cached(search::ONE_FILE)?
                .query_row([found.file], search::read_row)?,
            place: moment
                .prepare_cached(
                    "SELECT kind, number, label, confidence, inside FROM passages WHERE id = ?1",
                )?
                .query_row([id], |row| read_place(row, 0))?,
            snippet: beginning(&text),
        });
    }
    Ok(Page {
        items,
        next_cursor: None,
    })
}

/// The first words, on one line. Nothing is marked, because no word had to be the same.
fn beginning(text: &str) -> Vec<TextPart> {
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((at, _)) = text.char_indices().nth(SNIPPET) {
        let end = text[..at].rfind(' ').unwrap_or(at);
        text.truncate(end);
        text.push('…');
    }
    vec![TextPart { text, hit: false }]
}

/// Text that may answer a question, the most promising first: found by words with `expression`, which is in
/// SQLite's search language and made by the app, never typed, and by meaning if there is a vector.
pub fn for_question(
    connection: &Connection,
    expression: Option<&str>,
    by_meaning: Option<(&dyn MeaningModel, &[f32])>,
    query: &SearchQuery,
    limit: usize,
) -> Result<Vec<FoundText>> {
    let moment = connection.unchecked_transaction()?;
    let mut found: Vec<(i64, i64, String)> = Vec::new();
    if let Some((model, wanted)) = by_meaning {
        for one in closest(&moment, model, wanted, query)?
            .into_iter()
            .take(limit)
        {
            let (first, text) = text_of(&moment, one.part)?;
            found.push((first, one.file, text));
        }
    }
    let mut by_words = Vec::new();
    if let Some(expression) = expression {
        let mut binds = Binds::default();
        let wanted = binds.text(expression);
        let conditions = search::filters(&moment, query, &mut binds)?.join(" AND ");
        let take = binds.number(limit as i64);
        by_words = moment
            .prepare(&format!(
                "WITH hits AS MATERIALIZED (
                     SELECT rowid AS id, rank AS score FROM passages_fts WHERE passages_fts MATCH {wanted})
                 SELECT p.id, p.file_id, p.text
                 FROM hits h JOIN passages p ON p.id = h.id JOIN files f ON f.id = p.file_id
                 WHERE {conditions} ORDER BY h.score, p.id LIMIT {take}"
            ))?
            .query_map(params_from_iter(binds.0), |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<(i64, i64, String)>>>()?;
    }
    // One from each list in turn, so that neither way of searching can push the other out.
    let mut merged: Vec<(i64, i64, String)> = Vec::new();
    let (mut meaning, mut words) = (found.into_iter(), by_words.into_iter());
    loop {
        let next = [words.next(), meaning.next()];
        if next.iter().all(Option::is_none) {
            break;
        }
        for one in next.into_iter().flatten() {
            // The same text from both ways of searching counts once, with the words around it.
            let holds = |big: &(i64, i64, String), small: &(i64, i64, String)| {
                big.1 == small.1 && big.2.contains(&small.2)
            };
            if merged.iter().any(|known| holds(known, &one)) {
                continue;
            }
            if let Some(at) = merged.iter().position(|known| holds(&one, known)) {
                merged.retain(|known| !holds(&one, known));
                merged.insert(at, one);
            } else {
                merged.push(one);
            }
        }
    }
    merged
        .into_iter()
        .map(|(id, file, text)| {
            let row = moment
                .prepare_cached(search::ONE_FILE)?
                .query_row([file], search::read_row)?;
            Ok(FoundText {
                id,
                title: title(&moment, file, &row.name)?,
                file: row,
                place: moment
                    .prepare_cached(
                        "SELECT kind, number, label, confidence, inside FROM passages WHERE id = ?1",
                    )?
                    .query_row([id], |row| read_place(row, 0))?,
                text,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_at_the_end_of_a_line_a_sentence_or_a_word() {
        assert_eq!(cut("short"), 5);
        for end in ["\n", ". ", " "] {
            let text = format!("{}{end}", "word".repeat(200)).repeat(4);
            let first = &text[..cut(&text)];
            assert!(first.trim_end().ends_with("word") || first.ends_with('.'));
            assert!(first.len() <= 3 * PART);
        }
        // Without any place to cut, and with letters of three bytes.
        for text in ["x".repeat(9000), "नमस्ते".repeat(900), "語".repeat(5000)] {
            let (mut rest, mut pieces) = (text.as_str(), 0);
            while !rest.is_empty() {
                let at = cut(rest);
                assert!(at > 0 && fits(&rest[..at]) || rest.len() == at);
                rest = &rest[at..];
                pieces += 1;
            }
            assert!(pieces > 1);
        }
    }

    #[test]
    fn the_middle_of_two_vectors_counts_both_the_same() {
        assert_eq!(middle(&[10.0, 0.0], &[0.0, 0.5]), [1.0, 1.0]);
        assert_eq!(middle(&[1.0, 0.0], &[-1.0, 0.0]), [1.0, 0.0]);
    }
}
