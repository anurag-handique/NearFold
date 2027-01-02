//! Opening the index and bringing it up to the current version.

use crate::error::{Error, ErrorCode, Result};
use crate::meaning;
use rusqlite::{Connection, TransactionBehavior};
use std::path::Path;
use std::time::Duration;

/// Applied in order. The position in this list, counted from 1, is the version it creates.
const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/0001_init.sql"),
    include_str!("../../migrations/0002_copies.sql"),
    include_str!("../../migrations/0003_queue.sql"),
    include_str!("../../migrations/0004_texts.sql"),
    include_str!("../../migrations/0005_saved.sql"),
    include_str!("../../migrations/0006_groups.sql"),
    include_str!("../../migrations/0007_prints.sql"),
    include_str!("../../migrations/0008_notes.sql"),
    include_str!("../../migrations/0009_meaning.sql"),
    include_str!("../../migrations/0010_automatic.sql"),
    include_str!("../../migrations/0011_inside_zip.sql"),
    include_str!("../../migrations/0012_versions.sql"),
    include_str!("../../migrations/0013_knowledge.sql"),
    include_str!("../../migrations/0014_watching.sql"),
    include_str!("../../migrations/0015_code.sql"),
    include_str!("../../migrations/0016_pieces.sql"),
];

/// "NFLD": marks the file as ours, so another program's database is never modified.
pub const APPLICATION_ID: i32 = 0x4E46_4C44;

/// Opens the index, creating or upgrading it when needed.
pub fn open(path: &Path) -> Result<Connection> {
    open_with(path, MIGRATIONS)
}

/// Opens another connection to an index that `open` has already prepared.
pub fn connect(path: &Path) -> Result<Connection> {
    let connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(10))?;
    connection.set_prepared_statement_cache_capacity(64);
    // Deleted entries are overwritten, because they can be text from a document.
    // A cache of up to 32 MB for each connection, filled only as needed. SQLite's own 2 MB is too
    // small for the name index of a large folder and made both scanning and searching much slower.
    connection.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL; PRAGMA cache_size = -32768;
         PRAGMA secure_delete = ON;",
    )?;
    meaning::register(&connection)?;
    Ok(connection)
}

fn open_with(path: &Path, migrations: &[&str]) -> Result<Connection> {
    let mut connection = connect(path)?;
    let pragma = |name| connection.pragma_query_value(None, name, |row| row.get::<_, i32>(0));
    let version = pragma("user_version")? as usize;
    let application = pragma("application_id")?;
    let tables: i64 =
        connection.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;

    if application != APPLICATION_ID && (application != 0 || version != 0 || tables != 0) {
        return Err(Error::new(
            ErrorCode::IndexDamaged,
            "The index file was not made by Neofile, so it was left unchanged.",
        ));
    }
    if version > migrations.len() {
        return Err(Error::new(
            ErrorCode::IndexTooNew,
            "The index was made by a newer version of Neofile, so it was left unchanged. Install \
             the newer version to use it.",
        ));
    }
    let problem: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if problem != "ok" {
        return Err(Error::damaged());
    }

    connection.pragma_update(None, "journal_mode", "WAL")?;
    for (position, sql) in migrations.iter().enumerate().skip(version) {
        // A crash part of the way leaves the previous version, never half of this one.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
        transaction.pragma_update(None, "user_version", position as i32 + 1)?;
        transaction.commit()?;
    }
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn version(connection: &Connection) -> i32 {
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn a_new_index_opens_at_the_current_version_and_again_later() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        assert_eq!(version(&open(&path).unwrap()) as usize, MIGRATIONS.len());
        assert_eq!(version(&open(&path).unwrap()) as usize, MIGRATIONS.len());
    }

    #[test]
    fn an_older_index_is_upgraded_and_keeps_its_data() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        let first = open(&path).unwrap();
        first
            .execute("INSERT INTO app_settings VALUES ('kept', 'yes')", [])
            .unwrap();
        drop(first);

        let next = [MIGRATIONS, &["CREATE TABLE added_later (id INTEGER);"]].concat();
        let upgraded = open_with(&path, &next).unwrap();
        assert_eq!(version(&upgraded) as usize, next.len());
        let kept: String = upgraded
            .query_row("SELECT value FROM app_settings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "yes");
        upgraded
            .execute("INSERT INTO added_later VALUES (1)", [])
            .unwrap();
    }

    #[test]
    fn a_version_1_index_keeps_everything_in_it() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        let first = open_with(&path, &MIGRATIONS[..1]).unwrap();
        first
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, 'C:/a', 5);
                 INSERT INTO exclusions (root_id, kind, pattern) VALUES (1, 'extension', 'tmp');
                 INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);
                 INSERT INTO files (id, dir_id, name, size, full_hash, added_scan)
                     VALUES (7, 1, 'kept name.txt', 3, x'0102', 1);
                 INSERT INTO scan_jobs (id, root_id, state, started_ns) VALUES (1, 1, 'completed', 9);
                 INSERT INTO scan_errors (job_id, path, reason) VALUES (1, 'x', 'in_use');
                 INSERT INTO app_settings VALUES ('appearance.theme', 'dark');",
            )
            .unwrap();
        drop(first);

        let upgraded = open(&path).unwrap();
        assert_eq!(version(&upgraded) as usize, MIGRATIONS.len());
        let kept: String = upgraded
            .query_row(
                "SELECT f.name || hex(f.full_hash) || ifnull(f.content_type, '-') || j.kind || j.state || e.reason
                        || r.path || x.pattern || s.value
                 FROM files_fts t JOIN files f ON f.id = t.rowid, scan_jobs j, scan_errors e,
                      scan_roots r, exclusions x, app_settings s
                 WHERE files_fts MATCH '\"name\"' AND s.key = 'appearance.theme'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, "kept name.txt0102-scancompletedin_useC:/atmpdark");
        // Storing the text of documents was not part of it, so that waits for a yes.
        let contents: String = upgraded
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'search.contents'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(contents, "off");
    }

    /// The first people to try Neofile have version 4.
    #[test]
    fn a_version_4_index_keeps_everything_in_it() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        let first = open_with(&path, &MIGRATIONS[..4]).unwrap();
        first
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, 'C:/a', 5);
                 INSERT INTO exclusions (root_id, kind, pattern) VALUES (1, 'extension', 'tmp');
                 INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);
                 INSERT INTO files (id, dir_id, name, size, full_hash, added_scan)
                     VALUES (7, 1, 'kept name.txt', 3, x'0102', 1);
                 INSERT INTO documents VALUES (7, NULL, 0, 1);
                 INSERT INTO passages (id, file_id, kind, number, text)
                     VALUES (3, 7, 'lines', 1, 'a quince tree');
                 INSERT INTO scan_jobs (id, root_id, state, kind, started_ns)
                     VALUES (1, 1, 'paused', 'texts', 9);
                 INSERT INTO app_settings VALUES ('appearance.theme', 'dark');",
            )
            .unwrap();
        let tables = |connection: &Connection| -> Vec<(String, i64)> {
            let names: Vec<String> = connection
                .prepare(
                    "SELECT name FROM sqlite_schema WHERE type = 'table'
                     AND name NOT LIKE '%fts%' AND name NOT LIKE 'sqlite%' ORDER BY name",
                )
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            names
                .into_iter()
                .map(|name| {
                    let sql = format!("SELECT count(*) FROM {name}");
                    let count = connection.query_row(&sql, [], |row| row.get(0)).unwrap();
                    (name, count)
                })
                .collect()
        };
        let before = tables(&first);
        drop(first);

        let upgraded = open(&path).unwrap();
        assert_eq!(version(&upgraded) as usize, MIGRATIONS.len());
        let after = tables(&upgraded);
        for (name, count) in &before {
            assert!(after.contains(&(name.clone(), *count)), "{name}");
        }
        let found: String = upgraded
            .query_row(
                "SELECT f.name || hex(f.full_hash) || p.text || j.state || j.kind
                 FROM passages_fts t JOIN passages p ON p.id = t.rowid
                 JOIN files f ON f.id = p.file_id, scan_jobs j
                 WHERE passages_fts MATCH 'quince'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, "kept name.txt0102a quince treepausedtexts");
    }

    #[test]
    fn a_failed_upgrade_leaves_the_old_version_usable() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        drop(open(&path).unwrap());
        let broken = [MIGRATIONS, &["CREATE TABLE half (id INTEGER); NOT SQL;"]].concat();
        assert!(open_with(&path, &broken).is_err());
        let connection = open(&path).unwrap();
        assert_eq!(version(&connection) as usize, MIGRATIONS.len());
        assert!(
            connection
                .execute("INSERT INTO half VALUES (1)", [])
                .is_err()
        );
    }

    #[test]
    fn a_newer_index_is_refused_and_not_changed() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("index.db");
        let connection = open(&path).unwrap();
        connection.pragma_update(None, "user_version", 999).unwrap();
        drop(connection);
        let before = fs::read(&path).unwrap();
        assert_eq!(open(&path).unwrap_err().code, ErrorCode::IndexTooNew);
        assert!(fs::read(&path).unwrap() == before);
    }

    #[test]
    fn a_damaged_or_foreign_file_is_refused_and_not_changed() {
        let temp = tempfile::tempdir().unwrap();
        let garbage = temp.path().join("garbage.db");
        fs::write(&garbage, vec![7_u8; 8192]).unwrap();
        assert_eq!(open(&garbage).unwrap_err().code, ErrorCode::IndexDamaged);
        assert!(fs::read(&garbage).unwrap() == vec![7_u8; 8192]);

        let foreign = temp.path().join("foreign.db");
        let connection = Connection::open(&foreign).unwrap();
        connection
            .execute_batch("CREATE TABLE theirs (id INTEGER)")
            .unwrap();
        drop(connection);
        let before = fs::read(&foreign).unwrap();
        assert_eq!(open(&foreign).unwrap_err().code, ErrorCode::IndexDamaged);
        assert!(fs::read(&foreign).unwrap() == before);
    }

    #[test]
    fn the_documented_schema_is_the_real_one() {
        let documented = include_str!("../../../../docs/schema.sql");
        assert_eq!(
            documented.replace("\r\n", "\n"),
            MIGRATIONS.join("\n").replace("\r\n", "\n")
        );
    }
}
