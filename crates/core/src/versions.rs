//! DUP-04: likely versions of one document. The rules are in `nearfold_versions`; this hands it what the
//! index knows and keeps what the person decided. No file is opened or changed.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::groups;
use crate::search;
use crate::similar;
use crate::types::{FileRow, Page};
use nearfold_versions::{Decision, File, Mark, Note, Stage, group};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::Serialize;
use std::collections::HashMap;

const PAGE: usize = 50;
/// Shown for one group. The rest is only counted.
const MEMBERS: usize = 50;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMember {
    pub file: FileRow,
    /// What its name says, such as `v2` or `final`. It is not checked.
    pub marks: Vec<String>,
    /// The file it has this in common with.
    pub with: i64,
    /// `None` when only the person's decision joined them.
    pub percent: Option<u8>,
    pub same_text: bool,
    pub same_title: bool,
    pub by_person: bool,
}

/// Something to look at before relying on a version.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VersionNote {
    NumberAndDate { highest: i64, newest: i64 },
    ChangedAfterFinal { last: i64, newer: i64 },
    SeveralFinal,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionGroup {
    pub members: Vec<VersionMember>,
    pub more: i64,
    pub notes: Vec<VersionNote>,
}

impl Engine {
    pub fn list_versions(&self, cursor: Option<&str>) -> Result<Page<VersionGroup>> {
        let start: usize = cursor
            .map_or(Ok(0), str::parse)
            .map_err(|_| Error::invalid("The next page could not be found."))?;
        let (documents, decisions) = self.with(|index| {
            index.read_with(|connection| Ok((similar::load(connection)?, decisions(connection)?)))
        })?;
        // The index is free while they are compared.
        let files: Vec<File<'_>> = documents.iter().map(similar::Known::file).collect();
        let found = group(&files, &similar::pairs(&documents), &decisions, &|| false)
            .map_err(|_| Error::invalid("Stopped."))?;
        self.with(|index| {
            index.read_with(|connection| {
                let total = found.len();
                let mut items = Vec::new();
                for group in found.into_iter().skip(start).take(PAGE) {
                    items.extend(show(connection, group)?);
                }
                Ok(Page {
                    items,
                    next_cursor: (total > start + PAGE).then(|| (start + PAGE).to_string()),
                })
            })
        })
    }

    /// Says that `file` is, or with `apart` false is no longer said to be, no version of any of `others`.
    pub fn set_versions_apart(&self, file: i64, others: &[i64], apart: bool) -> Result<()> {
        if others.len() > MEMBERS * 4 || others.contains(&file) {
            return Err(Error::invalid("These files cannot be kept apart."));
        }
        self.with(|index| index.change(|connection| set_apart(connection, file, others, apart)))
    }
}

fn set_apart(connection: &Connection, file: i64, others: &[i64], apart: bool) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let one = groups::mark(&transaction, file)?;
    for other in others {
        let other = groups::mark(&transaction, *other)?;
        let pair = (one.min(other), one.max(other));
        if apart {
            transaction.execute(
                "INSERT OR REPLACE INTO version_decisions (one_id, other_id, together) VALUES (?1, ?2, 0)",
                pair,
            )?;
        } else {
            transaction.execute(
                "DELETE FROM version_decisions WHERE one_id = ?1 AND other_id = ?2",
                pair,
            )?;
        }
    }
    groups::forget_unused(&transaction)?;
    Ok(transaction.commit()?)
}

fn decisions(connection: &Connection) -> Result<Vec<Decision>> {
    let found = connection
        .prepare_cached(
            "SELECT a.file_id, b.file_id, d.together FROM version_decisions d
             JOIN marked_files a ON a.id = d.one_id JOIN marked_files b ON b.id = d.other_id
             WHERE a.file_id IS NOT NULL AND b.file_id IS NOT NULL",
        )?
        .query_map([], |row| {
            let (one, other) = (row.get(0)?, row.get(1)?);
            Ok(if row.get(2)? {
                Decision::Together(one, other)
            } else {
                Decision::Apart(one, other)
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(found)
}

/// `None` when too many of its files have left the index while the list was made.
fn show(connection: &Connection, group: nearfold_versions::Group) -> Result<Option<VersionGroup>> {
    let mut select = connection.prepare_cached(search::ONE_FILE)?;
    let more = group.members.len().saturating_sub(MEMBERS) as i64;
    let members: Vec<VersionMember> = group
        .members
        .into_iter()
        .take(MEMBERS)
        .filter_map(|member| {
            let reason = member.reason;
            Some(VersionMember {
                file: select.query_row([member.file], search::read_row).ok()?,
                marks: member.marks.iter().map(mark).collect(),
                with: reason.with,
                percent: reason.percent,
                same_text: reason.same_text,
                same_title: reason.same_title,
                by_person: reason.by_person,
            })
        })
        .collect();
    let shown: HashMap<i64, ()> = members.iter().map(|member| (member.file.id, ())).collect();
    let known = |one: i64, other: i64| shown.contains_key(&one) && shown.contains_key(&other);
    let notes = group
        .notes
        .iter()
        .filter_map(|note| match *note {
            Note::NumberAndDateDisagree { highest, newest } => {
                known(highest, newest).then_some(VersionNote::NumberAndDate { highest, newest })
            }
            Note::ChangedAfterFinal { last, newer } => {
                known(last, newer).then_some(VersionNote::ChangedAfterFinal { last, newer })
            }
            Note::SeveralFinal => Some(VersionNote::SeveralFinal),
        })
        .collect();
    Ok((members.len() > 1).then_some(VersionGroup {
        members,
        more,
        notes,
    }))
}

fn mark(mark: &Mark) -> String {
    match mark {
        Mark::Number(parts) => {
            let parts: Vec<String> = parts.iter().map(u32::to_string).collect();
            format!("v{}", parts.join("."))
        }
        Mark::Copy(None) => "copy".into(),
        Mark::Copy(Some(number)) => format!("copy {number}"),
        Mark::Stage(stage) => match stage {
            Stage::Draft => "draft",
            Stage::Revised => "revised",
            Stage::Final => "final",
            Stage::Signed => "signed",
            Stage::Old => "old",
            Stage::New => "new",
        }
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn a_decision_keeps_two_files_apart_until_taken_back() {
        let temp = tempfile::tempdir().unwrap();
        let connection = db::open(&temp.path().join("index.db")).unwrap();
        connection
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, '/x', 0);
                 INSERT INTO directories (id, root_id, rel_path, seen_scan) VALUES (1, 1, '', 0);
                 INSERT INTO files (id, dir_id, name, size, added_scan)
                     VALUES (1, 1, 'a', 1, 0), (2, 1, 'b', 1, 0);",
            )
            .unwrap();
        set_apart(&connection, 2, &[1], true).unwrap();
        assert_eq!(decisions(&connection).unwrap().len(), 1);
        set_apart(&connection, 2, &[1], false).unwrap();
        assert!(decisions(&connection).unwrap().is_empty());
        let left: i64 = connection
            .query_row("SELECT count(*) FROM marked_files", [], |row| row.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }
}
