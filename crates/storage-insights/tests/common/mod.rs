//! A made-up index with the real tables, from docs/schema.sql. No file exists on the disk.

#![allow(dead_code)]

use rusqlite::Connection;

pub const DAY: i64 = 86_400 * 1_000_000_000;
/// A day in the middle of 2026, so that the tests do not depend on the clock.
pub const NOW: i64 = 1_781_000_000 * 1_000_000_000;
pub const MB: i64 = 1024 * 1024;

pub fn index() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(include_str!("../../../../docs/schema.sql"))
        .unwrap();
    connection
}

pub fn root(connection: &Connection, id: i64, path: &str) {
    connection
        .execute(
            "INSERT INTO scan_roots (id, path, added_ns) VALUES (?1, ?2, 1)",
            (id, path),
        )
        .unwrap();
    scanned(connection, id, NOW, "completed");
}

/// Records the end of a scan, as the scanner does.
pub fn scanned(connection: &Connection, root: i64, at: i64, state: &str) {
    connection
        .execute(
            "INSERT INTO scan_jobs (root_id, state, kind, started_ns, finished_ns)
             VALUES (?1, ?2, 'scan', ?3, ?3)",
            (root, state, at),
        )
        .unwrap();
    if state == "completed" {
        connection
            .execute(
                "UPDATE scan_roots SET last_scan_ns = ?2 WHERE id = ?1",
                (root, at),
            )
            .unwrap();
    }
}

pub fn folder(connection: &Connection, id: i64, root: i64, parent: Option<i64>, path: &str) {
    connection
        .execute(
            "INSERT INTO directories (id, root_id, parent_id, rel_path, seen_scan)
             VALUES (?1, ?2, ?3, ?4, 1)",
            (id, root, parent, path),
        )
        .unwrap();
}

/// A file last changed `age_days` before `NOW`.
pub fn file(connection: &Connection, folder: i64, name: &str, size: i64, age_days: i64) -> i64 {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    connection
        .execute(
            "INSERT INTO files (dir_id, name, ext, size, modified_ns, created_ns, added_scan)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, 1)",
            (folder, name, extension, size, NOW - age_days * DAY),
        )
        .unwrap();
    connection.last_insert_rowid()
}

pub fn hashed(connection: &Connection, file: i64, hash: u8) {
    connection
        .execute(
            "UPDATE files SET quick_hash = ?2, full_hash = ?2 WHERE id = ?1",
            (file, vec![hash; 32]),
        )
        .unwrap();
}
