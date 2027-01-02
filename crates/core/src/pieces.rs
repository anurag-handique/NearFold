//! The cleaned pieces of each document, which answers and search by meaning use. What the person reads and searches
//! stays as the reader found it.

use crate::error::Result;
use crate::types::PlaceKind;
use neofile_pieces::{Kind, Passage, VERSION, pieces};
use rusqlite::{Connection, Transaction, TransactionBehavior};

/// Documents whose pieces were not made yet, or by older rules.
fn without() -> String {
    format!("SELECT file_id FROM documents WHERE problem IS NULL AND pieces < {VERSION}")
}

pub fn any_without(connection: &Connection) -> Result<bool> {
    Ok(
        connection.query_row(&format!("SELECT EXISTS ({})", without()), [], |row| {
            row.get(0)
        })?,
    )
}

/// Makes the missing pieces from the text in the index. False when it was asked to stop.
pub fn add_missing(connection: &Connection, may_continue: impl Fn() -> bool) -> Result<bool> {
    let files: Vec<i64> = connection
        .prepare(&without())?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for file in files {
        if !may_continue() {
            return Ok(false);
        }
        let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
        store(&transaction, file)?;
        transaction.commit()?;
    }
    Ok(true)
}

struct Stored {
    id: i64,
    kind: PlaceKind,
    number: Option<i64>,
    label: Option<String>,
    inside: Option<String>,
    text: String,
}

/// Cuts the passages of a document that are in the index now. Nothing happens if it is not there.
pub fn store(transaction: &Connection, file: i64) -> Result<()> {
    let passages: Vec<Stored> = transaction
        .prepare_cached(
            "SELECT id, kind, number, label, inside, text FROM passages WHERE file_id = ?1 ORDER BY id",
        )?
        .query_map([file], |row| {
            Ok(Stored {
                id: row.get(0)?,
                kind: PlaceKind::parse(row.get_ref(1)?.as_str().unwrap_or_default()),
                number: row.get(2)?,
                label: row.get(3)?,
                inside: row.get(4)?,
                text: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let is_code: bool = transaction
        .prepare_cached(&format!(
            "SELECT EXISTS (SELECT 1 FROM files WHERE id = ?1 AND ext IN {})",
            crate::code::CODE
        ))?
        .query_row([file], |row| row.get(0))?;
    let given: Vec<Passage> = passages
        .iter()
        .map(|one| Passage {
            id: one.id,
            kind: match one.kind {
                PlaceKind::Page | PlaceKind::Slide => Kind::Page,
                PlaceKind::Sheet | PlaceKind::Row => Kind::Row,
                PlaceKind::Lines if is_code => Kind::Code,
                PlaceKind::Lines => Kind::Lines,
                // A stretch of speech is short, and goes on in the next one.
                PlaceKind::Section | PlaceKind::Time => Kind::Paragraph,
                PlaceKind::SlideNotes | PlaceKind::Note => Kind::Alone,
            },
            number: one.number,
            label: one.label.as_deref(),
            inside: one.inside.as_deref(),
            text: &one.text,
        })
        .collect();
    transaction
        .prepare_cached("DELETE FROM pieces WHERE file_id = ?1")?
        .execute([file])?;
    let known = transaction
        .prepare_cached("UPDATE documents SET pieces = ?2 WHERE file_id = ?1")?
        .execute((file, VERSION))?;
    if known == 0 {
        return Ok(());
    }
    let mut insert = transaction.prepare_cached(
        "INSERT INTO pieces (file_id, first, last, number, heading, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for piece in pieces(&given) {
        insert.execute((
            file,
            piece.first,
            piece.last,
            piece.number,
            piece.heading,
            piece.text,
        ))?;
    }
    Ok(())
}

/// Removes all pieces. Much faster than row by row.
pub fn forget_all(transaction: &Connection) -> Result<()> {
    let trigger: String = transaction.query_row(
        "SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = 'pieces_ad'",
        [],
        |row| row.get(0),
    )?;
    transaction.execute_batch(&format!(
        "DROP TRIGGER pieces_ad;
         DELETE FROM pieces;
         INSERT INTO pieces_fts(pieces_fts) VALUES ('delete-all');
         UPDATE documents SET pieces = 0;
         {trigger};"
    ))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{SearchQuery, Within};
    use crate::{db, meaning, texts};
    use std::path::Path;
    use std::time::Instant;

    /// Prints counts and times, never names or text. Give it a copy: the index is changed.
    /// `NEOFILE_INDEX=C:/copy/index.db cargo test --release -p neofile-core -- --ignored --nocapture a_real_index`
    #[test]
    #[ignore = "needs a copy of a real index"]
    fn a_real_index_gets_its_pieces() {
        let path = std::env::var("NEOFILE_INDEX").expect("the copy of an index");
        let started = Instant::now();
        let connection = db::open(Path::new(&path)).unwrap();
        println!("opened in {:?}", started.elapsed());
        let count = |sql: &str| -> i64 { connection.query_row(sql, [], |row| row.get(0)).unwrap() };
        connection
            .execute_batch("UPDATE documents SET pieces = 0")
            .unwrap();
        let size = |connection: &Connection| {
            connection
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
                .unwrap();
            std::fs::metadata(&path).unwrap().len() / 1_000_000
        };
        let before = size(&connection);
        let started = Instant::now();
        assert!(add_missing(&connection, || true).unwrap());
        println!("cut in {:?}", started.elapsed());
        println!("index: {before} MB, then {} MB", size(&connection));
        for (what, sql) in [
            ("documents", "SELECT count(*) FROM documents WHERE problem IS NULL"),
            ("passages", "SELECT count(*) FROM passages"),
            ("letters in passages", "SELECT sum(length(text)) FROM passages"),
            ("pieces", "SELECT count(*) FROM pieces"),
            ("letters in pieces", "SELECT sum(length(text)) FROM pieces"),
            ("different pieces", "SELECT count(DISTINCT text) FROM pieces"),
            ("pieces under 60 letters", "SELECT count(*) FROM pieces WHERE length(text) < 60"),
            (
                "documents with text and no piece",
                "SELECT count(*) FROM documents d WHERE EXISTS (SELECT 1 FROM passages p WHERE p.file_id = d.file_id)
                     AND NOT EXISTS (SELECT 1 FROM pieces s WHERE s.file_id = d.file_id)",
            ),
        ] {
            println!("{what}: {}", count(sql));
        }
        for text in ["invoice", "the", "total amount", "payment date", "zzqqxx"] {
            let query = SearchQuery {
                text: text.into(),
                ..SearchQuery::default()
            };
            let started = Instant::now();
            let found = texts::search(&connection, &query).unwrap().items.len();
            println!("typed \"{text}\": {found} in {:?}", started.elapsed());
            let words: Vec<String> = text.split(' ').map(|word| format!("\"{word}\"")).collect();
            let started = Instant::now();
            let words = words.join(" OR ");
            let found =
                meaning::for_question(&connection, Some(&words), None, &Within::default(), 20)
                    .unwrap();
            println!(
                "asked \"{text}\": {} in {:?}",
                found.len(),
                started.elapsed()
            );
        }
    }
}
