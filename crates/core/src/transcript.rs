//! What is said in recordings and videos (DOC-11). The person asks for it file by file, and a program of its own
//! writes it down. It is kept as passages of the file, each with the time at which it starts, so search, answers and
//! the preview find it like other text. Reading the file's details again keeps it; another version of the file
//! does not.

use crate::copies::Peek;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode, Result};
use crate::pieces;
use crate::settings;
use crate::similar;
use crate::texts::{READ_AGAIN, clean};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::fs::File;

/// Short stretches that follow each other become one passage, so that words said together are found together.
const JOIN_MS: u64 = 15_000;
const PAUSE_MS: u64 = 3_000;

/// A recording that is open for reading, and which version of it that is.
pub struct Recording {
    pub file: File,
    pub size: u64,
    peek: Peek,
}

/// One stretch of speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// What a file's document row and transcript were.
pub(crate) struct Kept {
    partial: bool,
    /// The second, and what is said.
    passages: Vec<(i64, String)>,
}

impl Engine {
    /// Opens a recording to write down what is said in it.
    pub fn open_recording(&self, id: i64) -> Result<Recording> {
        let (peek, contents) = self.with(|index| {
            let details = index.get_file(id)?;
            if !details.recording {
                return Err(Error::invalid("This file is no recording or video."));
            }
            Ok((index.peek(id)?, index.get_settings()?))
        })?;
        if contents.get(settings::CONTENTS).map(String::as_str) != Some("on") {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "Switch on search inside files in Settings first.",
            ));
        }
        let file = peek.open().map_err(|_| cannot_open())?;
        let size = u64::try_from(peek.size()).map_err(|_| cannot_open())?;
        Ok(Recording { file, size, peek })
    }

    /// Keeps a transcript, in place of an older one. Returns how many passages it has.
    pub fn store_transcript(
        &self,
        id: i64,
        recording: &Recording,
        spoken: &[Spoken],
        complete: bool,
    ) -> Result<usize> {
        if !recording.peek.unchanged(&recording.file) {
            return Err(changed());
        }
        let passages = joined(spoken);
        self.with(|index| {
            index.change(|connection| store(connection, id, &recording.peek, &passages, complete))
        })?;
        Ok(passages.len())
    }
}

fn cannot_open() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "The file could not be opened, or it changed since the last scan.",
    )
}

fn changed() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "The file changed in the meantime. Scan the folder and try again.",
    )
}

fn joined(spoken: &[Spoken]) -> Vec<(i64, String)> {
    let mut passages: Vec<(i64, String)> = Vec::new();
    let (mut start, mut end) = (0, 0);
    for one in spoken {
        let text = clean(&one.text);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        let close = one.start_ms.saturating_sub(end) <= PAUSE_MS
            && one.end_ms.saturating_sub(start) <= JOIN_MS;
        match passages.last_mut() {
            Some((_, before)) if close => {
                before.push(' ');
                before.push_str(&text);
            }
            _ => {
                start = one.start_ms;
                passages.push((i64::try_from(start / 1000).unwrap_or(i64::MAX), text));
            }
        }
        end = one.end_ms;
    }
    passages
}

type Row = (
    String,
    Option<i64>,
    Option<String>,
    Option<f64>,
    Option<String>,
    String,
);

fn store(
    connection: &Connection,
    file: i64,
    peek: &Peek,
    passages: &[(i64, String)],
    complete: bool,
) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    if !settings::is_on(&transaction, settings::CONTENTS)? {
        return Err(Error::new(
            ErrorCode::NotAllowed,
            "Search inside files was switched off, so the transcript was not kept.",
        ));
    }
    let known: Option<i64> = transaction
        .query_row(
            "SELECT reader FROM documents WHERE file_id = ?1 AND problem IS NULL",
            [file],
            |row| row.get(0),
        )
        .optional()?;
    let others: Vec<Row> = transaction
        .prepare(
            "SELECT kind, number, label, confidence, inside, text FROM passages
             WHERE file_id = ?1 AND kind <> 'time' ORDER BY id",
        )?
        .query_map([file], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    // Everything made from the old text goes with this row.
    transaction.execute("DELETE FROM documents WHERE file_id = ?1", [file])?;
    let added = transaction.execute(
        "INSERT INTO documents (file_id, problem, partial, reader)
         SELECT id, NULL, ?4, ?5 FROM files
         WHERE id = ?1 AND size = ?2 AND modified_ns IS ?3 AND missing_ns IS NULL",
        (
            file,
            peek.size(),
            peek.modified_ns(),
            !complete,
            // Without its title and length yet, it is still read as usual.
            known.unwrap_or(READ_AGAIN),
        ),
    )?;
    if added == 0 {
        return Err(changed());
    }
    let print = similar::print(others.iter().map(|row| row.5.as_str()));
    let mut insert = transaction.prepare_cached(
        "INSERT INTO passages (file_id, kind, number, label, confidence, inside, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for (kind, number, label, confidence, inside, text) in &others {
        insert.execute((file, kind, number, label, confidence, inside, text))?;
    }
    drop(insert);
    similar::store(&transaction, file, &print)?;
    add(&transaction, file, passages)?;
    pieces::store(&transaction, file)?;
    transaction.commit()?;
    Ok(())
}

fn add(connection: &Connection, file: i64, passages: &[(i64, String)]) -> Result<()> {
    let mut insert = connection.prepare_cached(
        "INSERT INTO passages (file_id, kind, number, text) VALUES (?1, 'time', ?2, ?3)",
    )?;
    for (second, text) in passages {
        insert.execute((file, second, text))?;
    }
    Ok(())
}

/// The transcript of a file that is about to be read again, if it is still the same version.
pub(crate) fn take(connection: &Connection, file: i64, place: &Peek) -> Result<Option<Kept>> {
    let same = connection
        .prepare_cached(
            "SELECT t.partial FROM documents t JOIN files f ON f.id = t.file_id
             WHERE f.id = ?1 AND f.size = ?2 AND f.modified_ns IS ?3
                 AND EXISTS (SELECT 1 FROM passages p WHERE p.file_id = f.id AND p.kind = 'time')",
        )?
        .query_row((file, place.size(), place.modified_ns()), |row| row.get(0))
        .optional()?;
    let Some(partial) = same else {
        return Ok(None);
    };
    let passages = connection
        .prepare_cached(
            "SELECT number, text FROM passages WHERE file_id = ?1 AND kind = 'time' ORDER BY id",
        )?
        .query_map([file], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(Kept { partial, passages }))
}

pub(crate) fn put_back(connection: &Connection, file: i64, kept: Option<Kept>) -> Result<()> {
    let Some(kept) = kept else { return Ok(()) };
    // Its title may be unreadable now. What was said is still true.
    connection.execute(
        "UPDATE documents SET problem = NULL, partial = ?2 WHERE file_id = ?1",
        (file, kept.partial),
    )?;
    add(connection, file, &kept.passages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_stretches_are_joined_until_a_pause_or_a_quarter_of_a_minute() {
        let said = |start_ms, end_ms, text: &str| Spoken {
            start_ms,
            end_ms,
            text: text.into(),
        };
        let passages = joined(&[
            said(500, 2_000, " one\n"),
            said(2_500, 6_000, "two\u{0}"),
            said(6_000, 7_000, "  "),
            said(10_000, 12_000, "three"),
            said(12_100, 14_000, "four"),
            said(14_100, 26_000, "five"),
        ]);
        let expected = [(0, "one two"), (10, "three four"), (14, "five")];
        assert_eq!(passages, expected.map(|(at, text)| (at, text.to_owned())));
        assert!(joined(&[]).is_empty());
    }
}
