//! Searches the person saved. What they chose is stored, never what was found, so that a saved search always
//! gives current results.

use crate::error::{Error, ErrorCode, Result};
use crate::search;
use crate::types::{SavedChoices, SavedSearch, SearchQuery};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};

const MAX: i64 = 200;
const MAX_NAME: usize = 80;

pub fn list(connection: &Connection) -> Result<Vec<SavedSearch>> {
    let mut select = connection.prepare_cached(
        "SELECT id, name, search, in_folder AND root_id IS NULL, root_id
         FROM saved_searches ORDER BY name, id",
    )?;
    let mut rows = select.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        // One that this version cannot read is left alone and not shown.
        let Ok(mut search) = serde_json::from_str::<SavedChoices>(&row.get::<_, String>(2)?) else {
            continue;
        };
        search.root_id = row.get(4)?;
        found.push(SavedSearch {
            id: row.get(0)?,
            name: row.get(1)?,
            search,
            folder_gone: row.get(3)?,
        });
    }
    Ok(found)
}

pub fn save(connection: &Connection, name: &str, choices: &SavedChoices) -> Result<i64> {
    let name = clean_name(name)?;
    check(choices)?;
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    refuse_taken(&transaction, &name, None)?;
    let count: i64 =
        transaction.query_row("SELECT count(*) FROM saved_searches", [], |row| row.get(0))?;
    if count >= MAX {
        return Err(Error::invalid(
            "There are 200 saved searches. Delete one first.",
        ));
    }
    let root = choices.root_id;
    if let Some(root) = root {
        transaction
            .query_row("SELECT 1 FROM scan_roots WHERE id = ?1", [root], |_| Ok(()))
            .optional()?
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is not in Neofile."))?;
    }
    let text = serde_json::to_string(&SavedChoices {
        root_id: None,
        ..choices.clone()
    })
    .map_err(|_| Error::invalid("This search cannot be saved."))?;
    transaction.execute(
        "INSERT INTO saved_searches (name, search, in_folder, root_id) VALUES (?1, ?2, ?3, ?4)",
        (&name, &text, root.is_some(), root),
    )?;
    let id = transaction.last_insert_rowid();
    transaction.commit()?;
    Ok(id)
}

fn refuse_taken(connection: &Connection, name: &str, own: Option<i64>) -> Result<()> {
    let taken: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM saved_searches WHERE name = ?1 AND id IS NOT ?2)",
        (name, own),
        |row| row.get(0),
    )?;
    if taken {
        return Err(Error::invalid("A saved search has this name already."));
    }
    Ok(())
}

pub fn rename(connection: &Connection, id: i64, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    refuse_taken(&transaction, &name, Some(id))?;
    let changed = transaction.execute(
        "UPDATE saved_searches SET name = ?2 WHERE id = ?1",
        (id, &name),
    )?;
    if changed == 0 {
        return Err(Error::new(
            ErrorCode::NotFound,
            "That saved search was deleted.",
        ));
    }
    Ok(transaction.commit()?)
}

pub fn delete(connection: &Connection, id: i64) -> Result<()> {
    connection.execute("DELETE FROM saved_searches WHERE id = ?1", [id])?;
    Ok(())
}

/// Names that people type for things in the app. One line without hidden letters.
pub fn clean_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(Error::invalid("Enter a name."));
    }
    if name.chars().count() > MAX_NAME {
        return Err(Error::invalid("Enter a shorter name."));
    }
    if name.chars().any(char::is_control) {
        return Err(Error::invalid("Enter a name without special characters."));
    }
    Ok(name)
}

pub fn check(choices: &SavedChoices) -> Result<()> {
    search::check(&SearchQuery {
        text: choices.text.clone(),
        min_size: choices.min_size,
        max_size: choices.max_size,
        modified_after_ms: choices.modified_after_ms,
        modified_before_ms: choices.modified_before_ms,
        ..SearchQuery::default()
    })?;
    let known = |word: &String| {
        !word.is_empty()
            && word.len() <= 16
            && word.bytes().all(|letter| letter.is_ascii_lowercase())
    };
    if choices.file_type.as_ref().is_some_and(|word| !known(word)) {
        return Err(Error::invalid("The file type filter is not valid."));
    }
    let dates = choices.modified_after_ms.or(choices.modified_before_ms);
    if choices.period.is_some() && dates.is_some() {
        return Err(Error::invalid("The date filter is not valid."));
    }
    Ok(())
}
