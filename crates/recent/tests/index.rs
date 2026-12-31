//! The query runs against the index as the core's migrations make it.

use nearfold_recent::CANDIDATES_SQL;
use rusqlite::Connection;

#[test]
fn the_query_fits_the_schema() {
    let index = Connection::open_in_memory().unwrap();
    index
        .execute_batch(include_str!("../../../docs/schema.sql"))
        .unwrap();
    index
        .execute_batch(
            "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, '/made-up', 0);
             INSERT INTO directories (id, root_id, rel_path, seen_scan) VALUES (1, 1, 'a/b', 1);
             INSERT INTO files (id, dir_id, name, size, modified_ns, created_ns, added_scan, missing_ns)
             VALUES (1, 1, 'old', 1, 10, NULL, 1, NULL), (2, 1, 'copied', 1, 10, 90, 1, NULL),
                    (3, 1, 'new', 1, 80, NULL, 1, NULL), (4, 1, 'gone', 1, 85, NULL, 1, 5);",
        )
        .unwrap();
    let mut query = index.prepare(CANDIDATES_SQL).unwrap();
    let found: Vec<(i64, String, String)> = query
        .query_map((50, 100, 10), |row| {
            Ok((row.get(0)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let ids: Vec<i64> = found.iter().map(|row| row.0).collect();
    assert_eq!(ids, [2, 3]);
    assert_eq!(found[0].1, "/made-up");
    assert_eq!(found[0].2, "a/b");
}
