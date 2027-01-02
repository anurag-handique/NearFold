//! Search by meaning: vectors for the text that is already in the index, and finding the closest ones.
//!
//! This crate runs no model. The app supplies a [`MeaningModel`], which gets plain text and hands back lists
//! of numbers. Everything here is off until the person switches it on, and works on the stored text only: no
//! file is opened. A vector can give away what a text was about, so it is kept and deleted like the text.

use crate::db;
use crate::error::{Error, ErrorCode, Result};
use crate::jobs::Background;
use crate::pieces;
use crate::search::{self, Binds};
use crate::settings;
use crate::texts::{CANCELLED, NOT_AVAILABLE, place_of};
use crate::types::{
    ContentHit, FoundText, MeaningSummary, Page, Place, SearchQuery, TextPart, Within,
};
use neofile_vector_search::{self as vectors, MAX_RESULTS, Vectors};
use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params_from_iter,
};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// Pieces given to the model at once. Few, so that a search or a pause does not wait long.
const AT_ONCE: usize = 4;
/// Results of one search. Further down, the order says little.
const RESULTS: usize = 50;
/// Letters of a result that are shown.
const SNIPPET: usize = 220;
/// The model reads less than it was given.
pub const TOO_LONG: &str = "too_long";
/// A text is not split further than this.
const SMALLEST: usize = 40;
/// Of texts that are the same, this many are looked at, to find one that is not a scan.
const COPIES: usize = 2;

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
    /// The least similarity of a result in a list whose best one has this similarity. There is always something that
    /// is closest, so a list needs more than [`least`](Self::least).
    fn least_beside(&self, _best: f32) -> f32 {
        self.least()
    }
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
    let vectors = match Vectors::open(transaction, name, size) {
        Ok(known) => known,
        Err(error @ (vectors::Error::NotCreated | vectors::Error::OtherModel)) => {
            if matches!(error, vectors::Error::OtherModel) {
                forget_all(transaction)?;
            }
            Vectors::create(transaction, name, size).map_err(broken)?
        }
        Err(error) => return Err(broken(error)),
    };
    // In the same change as whatever deletes the piece, also when that is a deleted file or folder. SQLite can
    // give the number of a deleted piece to a new one.
    transaction.execute_batch(
        "CREATE TRIGGER IF NOT EXISTS pieces_vector_ad AFTER DELETE ON pieces WHEN old.meaning BEGIN
             DELETE FROM passage_vectors WHERE rowid = old.id;
         END;",
    )?;
    Ok(vectors)
}

/// Removes every vector. The text stays.
pub fn forget_all(transaction: &Connection) -> Result<()> {
    transaction.execute_batch(
        "DROP TRIGGER IF EXISTS pieces_vector_ad;
         UPDATE pieces SET meaning = 0 WHERE meaning;",
    )?;
    Vectors::remove_all(transaction).map_err(broken)
}

/// Whether the person wants it and there is text to search.
fn is_wanted(connection: &Connection) -> Result<bool> {
    Ok(settings::is_on(connection, settings::MEANING)?
        && settings::is_on(connection, settings::CONTENTS)?)
}

/// Documents with pieces that the model has not read, or that were not cut into pieces yet.
const UNDONE: &str = "documents t WHERE t.problem IS NULL
     AND (EXISTS (SELECT 1 FROM pieces s WHERE s.file_id = t.file_id AND s.meaning = 0)
         OR t.pieces = 0 AND EXISTS (SELECT 1 FROM passages p WHERE p.file_id = t.file_id))";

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

/// A piece that the model has not read yet.
#[derive(Clone, PartialEq, Eq)]
struct Part {
    id: i64,
    heading: Option<String>,
    text: String,
}

fn next_parts(connection: &Connection, file: i64) -> Result<Vec<Part>> {
    Ok(connection
        .prepare_cached(
            "SELECT id, heading, text FROM pieces WHERE file_id = ?1 AND meaning = 0
             ORDER BY id LIMIT ?2",
        )?
        .query_map((file, AT_ONCE as i64), |row| {
            Ok(Part {
                id: row.get(0)?,
                heading: row.get(1)?,
                text: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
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
    if !pieces::add_missing(&connection, || job.control.may_continue())? {
        return Ok(false);
    }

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
            // Read again meanwhile, so the numbers of the pieces may belong to other text.
            if next_parts(&transaction, file)? != parts {
                continue;
            }
            for (part, vector) in parts.iter().zip(made) {
                transaction
                    .prepare_cached("UPDATE pieces SET meaning = 1 WHERE id = ?1")?
                    .execute([part.id])?;
                vectors
                    .put(&transaction, &[(part.id, vector)], &|| false)
                    .map_err(broken)?;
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

fn read_parts(
    model: &dyn MeaningModel,
    title: &str,
    parts: &[Part],
    cancel: &AtomicBool,
) -> Answer<Vec<Vec<f32>>> {
    let texts: Vec<String> = parts
        .iter()
        .map(|part| match &part.heading {
            Some(heading) if heading != title => format!("{title}\n{heading}\n{}", part.text),
            _ => format!("{title}\n{}", part.text),
        })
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
    Ok(made)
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

/// The closest pieces that the filters let through, with how close they are. Empty as long as there are no vectors.
fn closest(
    connection: &Connection,
    model: &dyn MeaningModel,
    wanted: &[f32],
    query: &SearchQuery,
    file: Option<i64>,
) -> Result<Vec<(i64, f32)>> {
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
    let near = |among: Option<&[i64]>| -> Result<Vec<(i64, f32)>> {
        let hits = match among {
            None => vectors.search(connection, wanted, MAX_RESULTS, &|| false),
            Some(ids) => vectors.search_among(connection, wanted, ids, MAX_RESULTS, &|| false),
        };
        Ok(hits
            .map_err(broken)?
            .iter()
            .filter(|hit| hit.similarity >= model.least())
            .map(|hit| (hit.id, hit.similarity))
            .collect())
    };
    let allowed = |ids: Option<&[(i64, f32)]>| -> Result<HashSet<i64>> {
        let mut binds = Binds::default();
        let mut conditions = conditions(connection, query, file, &mut binds)?;
        if let Some(ids) = ids {
            let list: Vec<String> = ids.iter().map(|(id, _)| binds.number(*id)).collect();
            conditions += &format!(" AND s.id IN ({})", list.join(","));
        }
        Ok(connection
            .prepare(&format!(
                "SELECT s.id FROM pieces s JOIN files f ON f.id = s.file_id WHERE {conditions}"
            ))?
            .query_map(params_from_iter(binds.0), |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let mut found = near(None)?;
    let cut = found.len() == MAX_RESULTS;
    let wanted = allowed(Some(&found))?;
    found.retain(|(id, _)| wanted.contains(id));
    if cut && found.len() < RESULTS {
        // The places went to pieces outside of the chosen folder, so only those inside are compared.
        let inside: Vec<i64> = allowed(None)?.into_iter().collect();
        found = near(Some(&inside))?;
    }
    Ok(found)
}

/// A piece as it is in the index.
struct Found {
    piece: i64,
    file: i64,
    first: i64,
    number: Option<i64>,
    heading: Option<String>,
    text: String,
    /// It has a vector.
    compared: bool,
}

const PIECE: &str =
    "SELECT s.id, s.file_id, s.first, s.number, s.heading, s.text, s.meaning FROM pieces s";

fn read_found(row: &Row<'_>) -> rusqlite::Result<Found> {
    Ok(Found {
        piece: row.get(0)?,
        file: row.get(1)?,
        first: row.get(2)?,
        number: row.get(3)?,
        heading: row.get(4)?,
        text: row.get(5)?,
        compared: row.get(6)?,
    })
}

fn piece(connection: &Connection, id: i64) -> Result<Found> {
    Ok(connection
        .prepare_cached(&format!("{PIECE} WHERE s.id = ?1"))?
        .query_row([id], read_found)?)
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
    let (mut seen, mut texts) = (HashSet::new(), HashSet::new());
    let near = closest(&moment, model, wanted, query, None)?;
    let least = near
        .first()
        .map_or(0.0, |(_, best)| model.least_beside(*best));
    for (id, _) in near
        .into_iter()
        .take_while(|(_, similarity)| *similarity >= least)
    {
        let found = piece(&moment, id)?;
        // A long passage is listed once, where it fits best, and so is a text that several files have.
        if !seen.insert(found.first) || !texts.insert(letters(&found.text)) {
            continue;
        }
        items.push(ContentHit {
            id: found.first,
            file: moment
                .prepare_cached(search::ONE_FILE)?
                .query_row([found.file], search::read_row)?,
            place: place_of(&moment, found.first, found.number)?,
            snippet: beginning(&found.text),
        });
        if items.len() == RESULTS {
            break;
        }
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
    within: &Within,
    limit: usize,
) -> Result<Vec<FoundText>> {
    let query = &SearchQuery {
        root_id: within.root_id,
        extensions: within.extensions.clone(),
        ..SearchQuery::default()
    };
    search::check(query)?;
    let file = within.file_id;
    let moment = connection.unchecked_transaction()?;
    let mut by_sense = Vec::new();
    let mut similar = HashMap::new();
    if let Some((model, wanted)) = by_meaning {
        let near = closest(&moment, model, wanted, query, file)?;
        for (id, _) in near.iter().take(limit) {
            by_sense.push(piece(&moment, *id)?);
        }
        similar.extend(near);
    }
    let compared = !similar.is_empty();
    let (mut by_words, mut uncut) = (Vec::new(), Vec::new());
    if let Some(expression) = expression {
        by_words = with_words(&moment, expression, query, file, limit)?;
        // After an update, until every document was cut into pieces.
        if pieces::any_without(&moment)? {
            uncut = passages_with_words(&moment, expression, query, file, limit)?;
        }
    }
    // One from each list in turn, so that neither way of searching can push the other out.
    let mut merged: Vec<(Found, Place)> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut lists = [by_words, by_sense, uncut].map(Vec::into_iter);
    loop {
        let next = lists.each_mut().map(Iterator::next);
        if next.iter().all(Option::is_none) {
            break;
        }
        for one in next.into_iter().flatten() {
            let place = place_of(&moment, one.first, one.number)?;
            // A copy takes no second place. Of a scan and a clear text, the clear one is kept.
            let clear = |place: &Place| place.confidence.unwrap_or(100.0);
            match known.entry(letters(&one.text)) {
                Entry::Occupied(at) => {
                    let other = &mut merged[*at.get()];
                    if clear(&place) > clear(&other.1) {
                        *other = (one, place);
                    }
                }
                Entry::Vacant(at) => {
                    at.insert(merged.len());
                    merged.push((one, place));
                }
            }
        }
    }
    merged
        .into_iter()
        .map(|(one, place)| {
            let row = moment
                .prepare_cached(search::ONE_FILE)?
                .query_row([one.file], search::read_row)?;
            let title = title(&moment, one.file, &row.name)?;
            Ok(FoundText {
                similarity: match similar.get(&one.piece) {
                    Some(similarity) => Some(*similarity),
                    None => (compared && one.compared).then_some(0.0),
                },
                piece: one.piece,
                id: one.first,
                title: match one.heading {
                    Some(heading) if heading != title => format!("{title}: {heading}"),
                    _ => title,
                },
                file: row,
                place,
                text: one.text,
            })
        })
        .collect()
}

/// What makes two texts the same, whatever their spaces, marks and capitals are.
fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn conditions(
    connection: &Connection,
    query: &SearchQuery,
    file: Option<i64>,
    binds: &mut Binds,
) -> Result<String> {
    let mut all = search::filters(connection, query, binds)?;
    if let Some(file) = file {
        all.push(format!("f.id = {}", binds.number(file)));
    }
    Ok(all.join(" AND "))
}

/// Different pieces with words of the question, the best first.
fn with_words(
    connection: &Connection,
    expression: &str,
    query: &SearchQuery,
    file: Option<i64>,
    limit: usize,
) -> Result<Vec<Found>> {
    let mut binds = Binds::default();
    let wanted = binds.text(expression);
    let conditions = conditions(connection, query, file, &mut binds)?;
    let mut select = connection.prepare(&format!(
        "WITH hits AS MATERIALIZED (
             SELECT rowid AS id, rank AS score FROM pieces_fts WHERE pieces_fts MATCH {wanted})
         {PIECE} JOIN hits h ON h.id = s.id JOIN files f ON f.id = s.file_id
         WHERE {conditions} ORDER BY h.score, s.id"
    ))?;
    let mut rows = select.query(params_from_iter(binds.0))?;
    let (mut found, mut texts) = (Vec::new(), HashMap::new());
    // Copies do not use up the places, but one of them can be easier to read.
    while found.len() < limit
        && let Some(row) = rows.next()?
    {
        let one = read_found(row)?;
        let copies = texts.entry(letters(&one.text)).or_insert(0);
        *copies += 1;
        if *copies <= COPIES {
            found.push(one);
        }
    }
    Ok(found)
}

/// Whole passages of documents that have no pieces yet.
fn passages_with_words(
    connection: &Connection,
    expression: &str,
    query: &SearchQuery,
    file: Option<i64>,
    limit: usize,
) -> Result<Vec<Found>> {
    let mut binds = Binds::default();
    let wanted = binds.text(expression);
    let conditions = conditions(connection, query, file, &mut binds)?;
    let take = binds.number(limit as i64);
    Ok(connection
        .prepare(&format!(
            "WITH hits AS MATERIALIZED (
                 SELECT rowid AS id, rank AS score FROM passages_fts WHERE passages_fts MATCH {wanted})
             SELECT -p.id, p.file_id, p.id, p.number, NULL, p.text, 0
             FROM hits h JOIN passages p ON p.id = h.id JOIN files f ON f.id = p.file_id
             JOIN documents t ON t.file_id = p.file_id
             WHERE {conditions} AND t.pieces = 0 ORDER BY h.score, p.id LIMIT {take}"
        ))?
        .query_map(params_from_iter(binds.0), read_found)?
        .collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_two_vectors_counts_both_the_same() {
        assert_eq!(middle(&[10.0, 0.0], &[0.0, 0.5]), [1.0, 1.0]);
        assert_eq!(middle(&[1.0, 0.0], &[-1.0, 0.0]), [1.0, 0.0]);
    }
}
