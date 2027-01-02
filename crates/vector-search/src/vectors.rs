use crate::engine::watched;
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};

/// The most numbers a vector can have. It is sqlite-vec's own limit.
pub const MAX_SIZE: usize = 8192;
/// The most results of one search.
pub const MAX_RESULTS: usize = 1000;

/// sqlite-vec keeps vectors in blocks of this many.
const BLOCK: usize = 1024;

/// A passage found by [`Vectors::search`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// The number the vector was stored under.
    pub id: i64,
    /// How alike the directions are: 1 is the same, 0 is unrelated, -1 is opposite. What counts as a good
    /// match differs from model to model. It is not a probability.
    pub similarity: f32,
}

/// The vectors in one database, all from one model and of one size.
///
/// It holds no connection. Each call takes one, on which [`crate::register`] was called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vectors {
    size: usize,
}

impl Vectors {
    /// Makes the tables, or opens them if they are there.
    ///
    /// `model` says exactly which model makes the vectors, such as the SHA-256 of its file together with
    /// how it is used. Vectors of different models have nothing to do with each other, so another model or
    /// size is refused with [`Error::OtherModel`]. Then call [`Vectors::remove_all`] and start again.
    pub fn create(connection: &Connection, model: &str, size: usize) -> Result<Self> {
        if !(1..=MAX_SIZE).contains(&size) {
            return Err(Error::WrongSize);
        }
        all_or_nothing(connection, || {
            match Self::open(connection, model, size) {
                Err(Error::NotCreated) => {}
                done => return done,
            }
            // Vectors are stored with length 1. The plain distance then gives the same order as the angle.
            connection.execute_batch(&format!(
                "CREATE TABLE passage_vectors_model (model TEXT NOT NULL, size INTEGER NOT NULL);
                 CREATE VIRTUAL TABLE passage_vectors USING vec0(
                     vector float[{size}] distance_metric=l2, chunk_size={BLOCK}
                 );"
            ))?;
            connection.execute(
                "INSERT INTO passage_vectors_model (model, size) VALUES (?1, ?2)",
                params![model, size as i64],
            )?;
            Ok(Self { size })
        })
    }

    /// Opens the tables and changes nothing, so a read-only connection is enough.
    pub fn open(connection: &Connection, model: &str, size: usize) -> Result<Self> {
        if !exists(connection)? {
            return Err(Error::NotCreated);
        }
        let same = connection
            .query_row(
                "SELECT model = ?1 AND size = ?2 FROM passage_vectors_model",
                params![model, size as i64],
                |row| row.get(0),
            )
            .optional()?;
        match same {
            Some(true) => Ok(Self { size }),
            Some(false) => Err(Error::OtherModel),
            None => Err(Error::Damaged),
        }
    }

    /// Removes every vector, whichever model made them, and the tables too.
    pub fn remove_all(connection: &Connection) -> Result<()> {
        all_or_nothing(connection, || {
            connection.execute_batch(
                "DROP TABLE IF EXISTS passage_vectors; DROP TABLE IF EXISTS passage_vectors_model;",
            )?;
            Ok(())
        })
    }

    /// Stores vectors, and replaces those whose number is already there. If one of them is refused, or on
    /// cancelling, none is stored. So give a few hundred at a time, and a stop loses little work.
    ///
    /// Only the direction is kept, not the length.
    pub fn put<V: AsRef<[f32]>>(
        self,
        connection: &Connection,
        vectors: &[(i64, V)],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        all_or_nothing(connection, || {
            for (id, vector) in vectors {
                if cancelled() {
                    return Err(Error::Cancelled);
                }
                let bytes = self.prepare(vector.as_ref())?;
                let sql = if self.contains(connection, *id)? {
                    "UPDATE passage_vectors SET vector = ?2 WHERE rowid = ?1"
                } else {
                    "INSERT INTO passage_vectors (rowid, vector) VALUES (?1, ?2)"
                };
                connection
                    .prepare_cached(sql)?
                    .execute(params![id, bytes])?;
            }
            Ok(())
        })
    }

    /// Deletes vectors and says how many there were. Unknown numbers are no error. On cancelling, nothing
    /// is deleted.
    pub fn delete(
        self,
        connection: &Connection,
        ids: &[i64],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<usize> {
        all_or_nothing(connection, || {
            let mut deleted = 0;
            for &id in ids {
                if cancelled() {
                    return Err(Error::Cancelled);
                }
                if self.contains(connection, id)? {
                    remove(connection, id)?;
                    deleted += 1;
                }
            }
            Ok(deleted)
        })
    }

    /// The closest vectors, best first, at most `limit`. Every stored vector is compared, so none is missed.
    ///
    /// There is always a closest vector, also when nothing fits: look at [`Hit::similarity`]. `cancelled`
    /// is asked for every block of 1,024 vectors. It takes the place of a progress handler that was set on
    /// this connection.
    pub fn search(
        self,
        connection: &Connection,
        query: &[f32],
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Hit>> {
        self.find(connection, query, None, limit, cancelled)
    }

    /// The same among these passages alone, however far down they are in the whole list.
    pub fn search_among(
        self,
        connection: &Connection,
        query: &[f32],
        ids: &[i64],
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Hit>> {
        self.find(connection, query, Some(ids), limit, cancelled)
    }

    fn find(
        self,
        connection: &Connection,
        query: &[f32],
        among: Option<&[i64]>,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Hit>> {
        let query = self.prepare(query)?;
        if limit > MAX_RESULTS {
            return Err(Error::TooMany);
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if limit == 0 || among.is_some_and(<[i64]>::is_empty) {
            return Ok(Vec::new());
        }
        // Numbers only, as a list that SQLite reads.
        let among = among.map(|ids| {
            let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
            format!("[{}]", ids.join(","))
        });
        let found = watched(connection, cancelled, || -> Result<Vec<Hit>> {
            let mut statement = connection.prepare_cached(if among.is_some() {
                "SELECT rowid, distance FROM passage_vectors
                 WHERE vector MATCH ?1 AND k = ?2 AND rowid IN (SELECT value FROM json_each(?3))"
            } else {
                "SELECT rowid, distance FROM passage_vectors
                 WHERE vector MATCH ?1 AND k = ?2 AND ?3 IS NULL"
            })?;
            let rows = statement.query_map(params![query, limit as i64, among], |row| {
                let distance: f64 = row.get(1)?;
                Ok(Hit {
                    id: row.get(0)?,
                    // For directions of length 1: distance² = 2 - 2 × similarity.
                    similarity: (1.0 - distance * distance / 2.0).clamp(-1.0, 1.0) as f32,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        });
        // sqlite-vec reports a stop as an ordinary error, so ask why it stopped.
        let mut hits = found.map_err(|error| if cancelled() { Error::Cancelled } else { error })?;
        hits.sort_by(|a, b| b.similarity.total_cmp(&a.similarity).then(a.id.cmp(&b.id)));
        Ok(hits)
    }

    /// How many vectors are stored.
    pub fn count(self, connection: &Connection) -> Result<usize> {
        let count: i64 =
            connection.query_row("SELECT count(*) FROM passage_vectors_rowids", [], |row| {
                row.get(0)
            })?;
        Ok(count as usize)
    }

    /// Whether there is a vector for this passage. Preparing passages can so go on where it stopped.
    pub fn contains(self, connection: &Connection, id: i64) -> Result<bool> {
        Ok(connection
            .prepare_cached("SELECT 1 FROM passage_vectors_rowids WHERE rowid = ?1")?
            .exists([id])?)
    }

    /// Moves vectors together after many were deleted, and says how many were moved.
    ///
    /// sqlite-vec fills only its newest block and gives an older one back only when it is completely empty.
    /// Without this, an index of files that change often keeps growing and gets slower. Call it now and then
    /// when nothing else is going on. It changes no result, and what was done before cancelling is kept.
    pub fn tidy(self, connection: &Connection, cancelled: &dyn Fn() -> bool) -> Result<usize> {
        let scattered: Vec<i64> = connection
            .prepare(
                "SELECT rowid FROM passage_vectors_rowids WHERE chunk_id IN (
                     SELECT chunk_id FROM passage_vectors_rowids
                     GROUP BY chunk_id HAVING count(*) <= ?1
                 ) AND chunk_id < (SELECT max(chunk_id) FROM passage_vectors_chunks)
                 ORDER BY chunk_id",
            )?
            .query_map([BLOCK as i64 / 2], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut moved = 0;
        for group in scattered.chunks(BLOCK) {
            moved += all_or_nothing(connection, || {
                let mut moved = 0;
                for &id in group {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let vector: Option<Vec<u8>> = connection
                        .prepare_cached("SELECT vector FROM passage_vectors WHERE rowid = ?1")?
                        .query_row([id], |row| row.get(0))
                        .optional()?;
                    let Some(vector) = vector else { continue };
                    remove(connection, id)?;
                    connection
                        .prepare_cached(
                            "INSERT INTO passage_vectors (rowid, vector) VALUES (?1, ?2)",
                        )?
                        .execute(params![id, vector])?;
                    moved += 1;
                }
                Ok(moved)
            })?;
        }
        Ok(moved)
    }

    /// Checks a vector and gives it length 1, in the form that sqlite-vec stores.
    fn prepare(self, vector: &[f32]) -> Result<Vec<u8>> {
        if vector.len() != self.size {
            return Err(Error::WrongSize);
        }
        // sqlite-vec accepts "not a number" and then gives wrong results.
        if vector.iter().any(|value| !value.is_finite()) {
            return Err(Error::NotFinite);
        }
        // In double precision the largest and smallest values neither overflow nor vanish.
        let squares: f64 = vector.iter().map(|&value| f64::from(value).powi(2)).sum();
        if squares == 0.0 {
            return Err(Error::Empty);
        }
        let length = squares.sqrt();
        Ok(vector
            .iter()
            .flat_map(|&value| ((f64::from(value) / length) as f32).to_ne_bytes())
            .collect())
    }
}

fn exists(connection: &Connection) -> Result<bool> {
    Ok(connection
        .prepare(
            "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'passage_vectors_model'",
        )?
        .exists([])?)
}

fn remove(connection: &Connection, id: i64) -> Result<()> {
    connection
        .prepare_cached("DELETE FROM passage_vectors WHERE rowid = ?1")?
        .execute([id])?;
    Ok(())
}

/// Runs `work` in a transaction, or in a part of the one that is already open, and undoes it on an error.
fn all_or_nothing<T>(connection: &Connection, work: impl FnOnce() -> Result<T>) -> Result<T> {
    struct Undo<'a> {
        connection: &'a Connection,
        sql: &'static str,
    }
    impl Drop for Undo<'_> {
        fn drop(&mut self) {
            // After some errors, such as a full disk, SQLite has undone everything already. Then this
            // fails, and there is nothing left to undo.
            let _ = self.connection.execute_batch(self.sql);
        }
    }

    // Starting as a writer waits for another writer here, and not halfway through.
    let (start, finish, undo) = if connection.is_autocommit() {
        ("BEGIN IMMEDIATE", "COMMIT", "ROLLBACK")
    } else {
        (
            "SAVEPOINT neofile_vectors",
            "RELEASE neofile_vectors",
            "ROLLBACK TO neofile_vectors; RELEASE neofile_vectors",
        )
    };
    connection.execute_batch(start)?;
    let undo = Undo {
        connection,
        sql: undo,
    };
    let result = work()?;
    connection.execute_batch(finish)?;
    std::mem::forget(undo);
    Ok(result)
}
