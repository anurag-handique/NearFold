use nearfold_vector_search::{Error, Hit, MAX_RESULTS, MAX_SIZE, Vectors, register};
use rusqlite::{Connection, OpenFlags};
use std::cell::Cell;
use std::path::Path;

const NEVER: &dyn Fn() -> bool = &|| false;

fn connect(path: &Path) -> Connection {
    let connection = Connection::open(path).unwrap();
    // As the core does.
    connection
        .execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;",
        )
        .unwrap();
    register(&connection).unwrap();
    connection
}

fn memory(size: usize) -> (Connection, Vectors) {
    let connection = Connection::open_in_memory().unwrap();
    register(&connection).unwrap();
    let vectors = Vectors::create(&connection, "test", size).unwrap();
    (connection, vectors)
}

/// Made-up numbers, the same on every run.
struct Dice(u64);

impl Dice {
    fn vector(&mut self, size: usize) -> Vec<f32> {
        (0..size)
            .map(|_| {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
            })
            .collect()
    }

    fn numbered(&mut self, ids: impl Iterator<Item = i64>, size: usize) -> Vec<(i64, Vec<f32>)> {
        ids.map(|id| (id, self.vector(size))).collect()
    }
}

fn similarity(a: &[f32], b: &[f32]) -> f64 {
    let dot = |a: &[f32], b: &[f32]| -> f64 {
        a.iter()
            .zip(b)
            .map(|(&a, &b)| f64::from(a) * f64::from(b))
            .sum()
    };
    dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
}

fn ids(hits: &[Hit]) -> Vec<i64> {
    hits.iter().map(|hit| hit.id).collect()
}

fn blocks(connection: &Connection) -> i64 {
    connection
        .query_row("SELECT count(*) FROM passage_vectors_chunks", [], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn finds_exactly_what_comparing_everything_finds() {
    // Sizes with and without a rest when divided by 8 and 16, over several blocks.
    for size in [3, 30, 256] {
        let (connection, vectors) = memory(size);
        let mut dice = Dice(7);
        let stored = dice.numbered(1..=2500, size);
        vectors.put(&connection, &stored, NEVER).unwrap();
        assert_eq!(vectors.count(&connection).unwrap(), 2500);
        for _ in 0..10 {
            let query = dice.vector(size);
            let mut expected: Vec<(f64, i64)> = stored
                .iter()
                .map(|(id, vector)| (similarity(&query, vector), *id))
                .collect();
            expected.sort_by(|a, b| b.0.total_cmp(&a.0));
            let hits = vectors.search(&connection, &query, 20, NEVER).unwrap();
            assert_eq!(hits.len(), 20);
            for (hit, (similarity, _)) in hits.iter().zip(&expected) {
                assert!((f64::from(hit.similarity) - similarity).abs() < 1e-5);
            }
            // With three numbers each, two vectors can be too close to call.
            if size > 3 {
                assert_eq!(
                    ids(&hits),
                    expected[..20].iter().map(|one| one.1).collect::<Vec<_>>()
                );
            }
        }
    }
}

#[test]
fn the_length_of_a_vector_does_not_matter() {
    let (connection, vectors) = memory(2);
    let stored = [
        (1, [f32::MAX, f32::MAX]),
        (2, [f32::from_bits(1), 0.0]),
        (3, [0.0, 0.001]),
        (4, [-5.0, 0.0]),
    ];
    vectors.put(&connection, &stored, NEVER).unwrap();
    let hits = vectors
        .search(&connection, &[1000.0, 0.0], 10, NEVER)
        .unwrap();
    assert_eq!(ids(&hits), [2, 1, 3, 4]);
    for (hit, expected) in hits
        .iter()
        .zip([1.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, -1.0])
    {
        assert!((hit.similarity - expected).abs() < 1e-5, "{hit:?}");
    }
}

#[test]
fn equal_vectors_come_in_the_order_of_their_numbers() {
    let (connection, vectors) = memory(2);
    vectors
        .put(
            &connection,
            &[(9, [1.0, 1.0]), (4, [2.0, 2.0]), (6, [1.0, 1.0])],
            NEVER,
        )
        .unwrap();
    let hits = vectors.search(&connection, &[1.0, 1.0], 10, NEVER).unwrap();
    assert_eq!(ids(&hits), [4, 6, 9]);
}

#[test]
fn bad_vectors_are_refused_and_nothing_of_the_group_is_kept() {
    let (connection, vectors) = memory(3);
    let good = vec![1.0, 2.0, 3.0];
    for (bad, error) in [
        (vec![1.0, f32::NAN, 0.0], Error::NotFinite),
        (vec![f32::INFINITY, 0.0, 0.0], Error::NotFinite),
        (vec![0.0, 0.0, f32::NEG_INFINITY], Error::NotFinite),
        (vec![0.0, -0.0, 0.0], Error::Empty),
        (vec![1.0, 2.0], Error::WrongSize),
        (vec![1.0, 2.0, 3.0, 4.0], Error::WrongSize),
        (vec![], Error::WrongSize),
    ] {
        let group = [(1, good.clone()), (2, bad.clone()), (3, good.clone())];
        assert_eq!(vectors.put(&connection, &group, NEVER), Err(error));
        assert_eq!(vectors.count(&connection).unwrap(), 0);
        assert_eq!(vectors.search(&connection, &bad, 5, NEVER), Err(error));
        assert!(connection.is_autocommit());
    }
    vectors.put(&connection, &[(1, good)], NEVER).unwrap();
}

#[test]
fn impossible_sizes_and_too_many_results_are_refused() {
    let connection = Connection::open_in_memory().unwrap();
    register(&connection).unwrap();
    for size in [0, MAX_SIZE + 1, usize::MAX] {
        assert_eq!(
            Vectors::create(&connection, "test", size),
            Err(Error::WrongSize)
        );
    }
    let vectors = Vectors::create(&connection, "test", MAX_SIZE).unwrap();
    let query = vec![1.0; MAX_SIZE];
    assert_eq!(vectors.search(&connection, &query, 5, NEVER), Ok(vec![]));
    vectors.put(&connection, &[(1, &query)], NEVER).unwrap();
    assert_eq!(vectors.search(&connection, &query, 0, NEVER), Ok(vec![]));
    assert_eq!(
        vectors
            .search(&connection, &query, MAX_RESULTS, NEVER)
            .unwrap()
            .len(),
        1
    );
    let more = vectors.search(&connection, &query, MAX_RESULTS + 1, NEVER);
    assert_eq!(more, Err(Error::TooMany));
}

#[test]
fn the_largest_number_of_results_is_complete() {
    let (connection, vectors) = memory(4);
    let stored = Dice(3).numbered(1..=3000, 4);
    vectors.put(&connection, &stored, NEVER).unwrap();
    let hits = vectors
        .search(&connection, &stored[0].1, MAX_RESULTS, NEVER)
        .unwrap();
    assert_eq!((hits.len(), hits[0].id), (MAX_RESULTS, 1));
}

#[test]
fn a_vector_can_be_replaced_and_deleted() {
    let (connection, vectors) = memory(2);
    // Any number can be a passage, and the last one in a group wins.
    let first = [
        (i64::MIN, [1.0, 0.0]),
        (0, [1.0, 0.1]),
        (i64::MAX, [0.0, 1.0]),
        (0, [0.0, -1.0]),
    ];
    vectors.put(&connection, &first, NEVER).unwrap();
    assert_eq!(vectors.count(&connection).unwrap(), 3);
    let search = |query: [f32; 2]| ids(&vectors.search(&connection, &query, 10, NEVER).unwrap());
    assert_eq!(search([0.0, -1.0]), [0, i64::MIN, i64::MAX]);

    vectors
        .put(
            &connection,
            &[(i64::MAX, [0.0, -1.0]), (0, [0.0, 1.0])],
            NEVER,
        )
        .unwrap();
    assert_eq!(vectors.count(&connection).unwrap(), 3);
    assert_eq!(search([0.0, -1.0]), [i64::MAX, i64::MIN, 0]);

    assert!(vectors.contains(&connection, 0).unwrap());
    assert_eq!(vectors.delete(&connection, &[0, 0, 55], NEVER), Ok(1));
    assert!(!vectors.contains(&connection, 0).unwrap());
    assert_eq!(search([0.0, 1.0]), [i64::MIN, i64::MAX]);
    // The number can be used again, for something else.
    vectors.put(&connection, &[(0, [0.0, 1.0])], NEVER).unwrap();
    assert_eq!(search([0.0, 1.0]), [0, i64::MIN, i64::MAX]);
    assert_eq!(
        vectors.delete(&connection, &[0, i64::MIN, i64::MAX], NEVER),
        Ok(3)
    );
    assert!(search([0.0, 1.0]).is_empty());
}

#[test]
fn a_deleted_vector_is_gone_from_the_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("index.db");
    let connection = connect(&path);
    let vectors = Vectors::create(&connection, "test", 64).unwrap();
    let secret = Dice(99).vector(64);
    let length = secret
        .iter()
        .map(|&one| f64::from(one).powi(2))
        .sum::<f64>()
        .sqrt();
    let stored: Vec<u8> = secret
        .iter()
        .flat_map(|&one| ((f64::from(one) / length) as f32).to_ne_bytes())
        .collect();
    let in_file = || {
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        let file = std::fs::read(&path).unwrap();
        file.windows(32).any(|part| part == &stored[..32])
    };
    vectors
        .put(&connection, &[(1, secret), (2, vec![1.0; 64])], NEVER)
        .unwrap();
    assert!(in_file());
    vectors.delete(&connection, &[1], NEVER).unwrap();
    assert!(!in_file());
}

#[test]
fn cancelling_leaves_everything_as_it_was() {
    let (connection, vectors) = memory(8);
    let mut dice = Dice(5);
    vectors
        .put(&connection, &dice.numbered(1..=5000, 8), NEVER)
        .unwrap();
    let query = dice.vector(8);
    let before = vectors.search(&connection, &query, 50, NEVER).unwrap();

    // Says yes from the given question on.
    let asked = Cell::new(0);
    let after = |count: i32| {
        asked.set(0);
        let asked = &asked;
        move || {
            asked.set(asked.get() + 1);
            asked.get() > count
        }
    };
    for count in [0, 1, 500] {
        let more = dice.numbered(4000..=6000, 8);
        assert_eq!(
            vectors.put(&connection, &more, &after(count)),
            Err(Error::Cancelled)
        );
        let all: Vec<i64> = (1..=5000).collect();
        assert_eq!(
            vectors.delete(&connection, &all, &after(count)),
            Err(Error::Cancelled)
        );
        assert_eq!(vectors.count(&connection).unwrap(), 5000);
        assert!(connection.is_autocommit());
    }

    let questions = Cell::new(0);
    let count = || {
        questions.set(questions.get() + 1);
        false
    };
    vectors.search(&connection, &query, 50, &count).unwrap();
    // Five blocks, and at least one question for each.
    assert!(questions.get() >= 6, "{}", questions.get());
    for count in 0..questions.get() {
        assert_eq!(
            vectors.search(&connection, &query, 50, &after(count)),
            Err(Error::Cancelled),
            "{count}"
        );
    }
    // The question is no longer asked afterwards, and the next search works.
    assert_eq!(
        vectors.search(&connection, &query, 50, NEVER).unwrap(),
        before
    );
    let total = questions.get();
    vectors.count(&connection).unwrap();
    assert_eq!(questions.get(), total);
}

#[test]
fn a_panic_while_storing_leaves_the_connection_usable() {
    let (connection, vectors) = memory(2);
    vectors.put(&connection, &[(1, [1.0, 0.0])], NEVER).unwrap();
    let asked = Cell::new(false);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        vectors.put(&connection, &[(2, [1.0, 0.0]), (3, [1.0, 0.0])], &|| {
            assert!(!asked.replace(true), "on purpose");
            false
        })
    }));
    assert!(result.is_err());
    assert!(connection.is_autocommit());
    assert_eq!(vectors.count(&connection).unwrap(), 1);
}

#[test]
fn a_change_is_part_of_the_callers_transaction() {
    let temp = tempfile::tempdir().unwrap();
    let mut connection = connect(&temp.path().join("index.db"));
    let vectors = Vectors::create(&connection, "test", 2).unwrap();
    vectors.put(&connection, &[(1, [1.0, 0.0])], NEVER).unwrap();

    let transaction = connection.transaction().unwrap();
    vectors
        .put(&transaction, &[(2, [0.0, 1.0])], NEVER)
        .unwrap();
    vectors.delete(&transaction, &[1], NEVER).unwrap();
    // A refused group does not undo what came before it.
    let bad = [(3, [1.0, 0.0]), (4, [f32::NAN, 0.0])];
    assert_eq!(
        vectors.put(&transaction, &bad, NEVER),
        Err(Error::NotFinite)
    );
    let hits = vectors.search(&transaction, &[1.0, 0.0], 5, NEVER).unwrap();
    assert_eq!(ids(&hits), [2]);
    transaction.rollback().unwrap();
    let hits = vectors.search(&connection, &[1.0, 0.0], 5, NEVER).unwrap();
    assert_eq!(ids(&hits), [1]);

    let transaction = connection.transaction().unwrap();
    vectors
        .put(&transaction, &[(2, [0.0, 1.0])], NEVER)
        .unwrap();
    transaction.commit().unwrap();
    assert_eq!(vectors.count(&connection).unwrap(), 2);
}

#[test]
fn vectors_of_another_model_are_never_mixed_in() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("index.db");
    let connection = connect(&path);
    assert_eq!(Vectors::open(&connection, "one", 4), Err(Error::NotCreated));
    let vectors = Vectors::create(&connection, "one", 4).unwrap();
    vectors.put(&connection, &[(1, [1.0; 4])], NEVER).unwrap();
    for (model, size) in [("two", 4), ("one", 8), ("ONE", 4)] {
        assert_eq!(
            Vectors::create(&connection, model, size),
            Err(Error::OtherModel)
        );
        assert_eq!(
            Vectors::open(&connection, model, size),
            Err(Error::OtherModel)
        );
    }
    // Creating again keeps what is there.
    let vectors = Vectors::create(&connection, "one", 4).unwrap();
    assert_eq!(vectors.count(&connection).unwrap(), 1);

    Vectors::remove_all(&connection).unwrap();
    Vectors::remove_all(&connection).unwrap();
    assert_eq!(Vectors::open(&connection, "one", 4), Err(Error::NotCreated));
    let left: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
    let vectors = Vectors::create(&connection, "two", 8).unwrap();
    assert_eq!(vectors.count(&connection).unwrap(), 0);
}

#[test]
fn a_read_only_connection_can_search_while_another_one_writes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("index.db");
    let writer = connect(&path);
    let vectors = Vectors::create(&writer, "test", 2).unwrap();
    vectors.put(&writer, &[(1, [1.0, 0.0])], NEVER).unwrap();

    let reader = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    register(&reader).unwrap();
    let same = Vectors::open(&reader, "test", 2).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    vectors.put(&writer, &[(2, [1.0, 0.0])], NEVER).unwrap();
    assert_eq!(
        ids(&same.search(&reader, &[1.0, 0.0], 5, NEVER).unwrap()),
        [1]
    );

    let second = connect(&path);
    second.busy_timeout(std::time::Duration::ZERO).unwrap();
    assert_eq!(
        vectors.put(&second, &[(3, [1.0, 0.0])], NEVER),
        Err(Error::Busy)
    );
    writer.execute_batch("COMMIT").unwrap();
    assert_eq!(
        ids(&same.search(&reader, &[1.0, 0.0], 5, NEVER).unwrap()),
        [1, 2]
    );
    assert!(same.put(&reader, &[(3, [1.0, 0.0])], NEVER).is_err());
}

#[test]
fn tidying_gives_space_back_and_changes_no_result() {
    let (connection, vectors) = memory(16);
    let mut dice = Dice(11);
    vectors
        .put(&connection, &dice.numbered(1..=10_240, 16), NEVER)
        .unwrap();
    assert_eq!(blocks(&connection), 10);
    // Files change: old passages go, new ones come with new numbers.
    let gone: Vec<i64> = (1..=10_240).filter(|id| id % 10 != 0).collect();
    vectors.delete(&connection, &gone, NEVER).unwrap();
    vectors
        .put(&connection, &dice.numbered(20_001..=20_100, 16), NEVER)
        .unwrap();
    assert_eq!(blocks(&connection), 10);

    let query = dice.vector(16);
    let before = vectors.search(&connection, &query, 1000, NEVER).unwrap();
    assert_eq!(vectors.tidy(&connection, &|| true), Err(Error::Cancelled));
    assert_eq!(
        vectors.search(&connection, &query, 1000, NEVER).unwrap(),
        before
    );

    let moved = vectors.tidy(&connection, NEVER).unwrap();
    assert!((800..=1024).contains(&moved), "{moved}");
    assert!(blocks(&connection) <= 2, "{}", blocks(&connection));
    assert_eq!(vectors.count(&connection).unwrap(), 1124);
    assert_eq!(
        vectors.search(&connection, &query, 1000, NEVER).unwrap(),
        before
    );
    assert_eq!(vectors.tidy(&connection, NEVER), Ok(0));
}

#[test]
fn a_damaged_block_is_an_error_and_not_a_wrong_result() {
    let (connection, vectors) = memory(4);
    vectors
        .put(&connection, &Dice(1).numbered(1..=10, 4), NEVER)
        .unwrap();
    for damage in [
        "UPDATE passage_vectors_vector_chunks00 SET vectors = x'00'",
        "UPDATE passage_vectors_chunks SET rowids = x'00'",
        "UPDATE passage_vectors_chunks SET validity = x'00'",
        "DELETE FROM passage_vectors_vector_chunks00",
    ] {
        connection
            .execute_batch(&format!("SAVEPOINT test; {damage}"))
            .unwrap();
        assert_eq!(
            vectors.search(&connection, &[1.0; 4], 5, NEVER),
            Err(Error::Failed),
            "{damage}"
        );
        connection
            .execute_batch("ROLLBACK TO test; RELEASE test")
            .unwrap();
    }
    assert_eq!(
        vectors
            .search(&connection, &[1.0; 4], 5, NEVER)
            .unwrap()
            .len(),
        5
    );
}

/// How the core can keep vectors in step with its passages, and what a connection without the engine can do.
#[test]
fn a_trigger_deletes_the_vector_with_its_passage() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("index.db");
    let connection = connect(&path);
    connection
        .execute_batch(
            "CREATE TABLE files (id INTEGER PRIMARY KEY);
             CREATE TABLE passages (id INTEGER PRIMARY KEY,
                 file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE);
             INSERT INTO files VALUES (1), (2);
             INSERT INTO passages VALUES (1, 1), (2, 1), (3, 2);",
        )
        .unwrap();
    let vectors = Vectors::create(&connection, "test", 2).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER passages_vector_ad AFTER DELETE ON passages BEGIN
                 DELETE FROM passage_vectors WHERE rowid = old.id;
             END;",
        )
        .unwrap();
    vectors
        .put(
            &connection,
            &[(1, [1.0, 0.0]), (2, [1.0, 0.0]), (3, [1.0, 0.0])],
            NEVER,
        )
        .unwrap();
    connection
        .execute("DELETE FROM files WHERE id = 1", [])
        .unwrap();
    assert_eq!(
        ids(&vectors.search(&connection, &[1.0, 0.0], 5, NEVER).unwrap()),
        [3]
    );

    let without = Connection::open(&path).unwrap();
    let check: String = without
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    let count: i64 = without
        .query_row("SELECT count(*) FROM passages", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);
    // Nothing is deleted rather than half of it.
    assert!(without.execute("DELETE FROM passages", []).is_err());
}
