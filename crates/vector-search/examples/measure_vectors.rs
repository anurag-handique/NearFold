//! Measures speed and memory with made-up vectors, at the settings the core uses for its database.
//! Each step is a program run of its own, so that the memory shown is the memory of that step:
//! `cargo run --release -p nearfold-vector-search --example measure_vectors -- store <new file> <count> <size>`
//! `cargo run --release -p nearfold-vector-search --example measure_vectors -- search <file> <count> <size>`
//! `cargo run --release -p nearfold-vector-search --example measure_vectors -- search-mapped <file> <count> <size>`
//! `cargo run --release -p nearfold-vector-search --example measure_vectors -- change <file> <count> <size>`
//! `search-mapped` lets SQLite map the file into memory instead of reading it page by page.
//! The last step replaces and then deletes 1,000 vectors, so use a file once.

use nearfold_vector_search::{Error, Vectors, register};
use rusqlite::Connection;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const NEVER: &dyn Fn() -> bool = &|| false;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [step, file, count, size] = args.as_slice() else {
        panic!("store, search, search-mapped or change, then a file, a count and a size");
    };
    let count: i64 = count.parse().expect("a count");
    let size: usize = size.parse().expect("a size");
    let connection = Connection::open(file).unwrap();
    connection
        .execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA cache_size = -32768;
             PRAGMA secure_delete = ON;",
        )
        .unwrap();
    register(&connection).unwrap();
    let mut dice = Dice(count as u64);
    print!("{count} x {size}: ");
    match step.as_str() {
        "store" => {
            let vectors = Vectors::create(&connection, "made up", size).unwrap();
            let mut took = Duration::ZERO;
            for first in (1..=count).step_by(500) {
                let group: Vec<_> = (first..(first + 500).min(count + 1))
                    .map(|id| (id, dice.vector(size)))
                    .collect();
                let started = Instant::now();
                vectors.put(&connection, &group, NEVER).unwrap();
                took += started.elapsed();
            }
            connection
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
                .unwrap();
            let bytes = std::fs::metadata(file).unwrap().len();
            print!(
                "stored in {:.1} s, file {} MB",
                took.as_secs_f64(),
                bytes / 1_000_000
            );
        }
        "search" | "search-mapped" => {
            if step == "search-mapped" {
                connection
                    .execute_batch("PRAGMA mmap_size = 2147418112")
                    .unwrap();
            }
            let vectors = Vectors::open(&connection, "made up", size).unwrap();
            assert_eq!(vectors.count(&connection).unwrap() as i64, count);
            let mut times: Vec<f64> = (0..31)
                .map(|_| {
                    let query = dice.vector(size);
                    let started = Instant::now();
                    let hits = vectors.search(&connection, &query, 10, NEVER).unwrap();
                    assert_eq!(hits.len(), 10);
                    milliseconds(started)
                })
                .collect();
            let first = times.remove(0);
            times.sort_by(f64::total_cmp);
            let (median, slowest) = (times[times.len() / 2], times[times.len() - 1]);
            print!("search {median:.1} ms (slowest {slowest:.1}, first {first:.1})");
            print!(
                ", stopping took {:.1} ms",
                stop(vectors, &connection, &dice.vector(size), median)
            );
        }
        "change" => {
            let vectors = Vectors::open(&connection, "made up", size).unwrap();
            let ids: Vec<i64> = (1..=1000).map(|one| one * (count / 1000)).collect();
            let group: Vec<_> = ids.iter().map(|&id| (id, dice.vector(size))).collect();
            let started = Instant::now();
            vectors.put(&connection, &group, NEVER).unwrap();
            print!("1,000 replaced in {:.0} ms", milliseconds(started));
            let started = Instant::now();
            assert_eq!(vectors.delete(&connection, &ids, NEVER).unwrap(), 1000);
            print!(", deleted in {:.0} ms", milliseconds(started));
        }
        _ => panic!("store, search, search-mapped or change"),
    }
    println!("{}", peak_memory());
}

/// How long a search still runs after it was cancelled halfway: the longest of ten.
fn stop(vectors: Vectors, connection: &Connection, query: &[f32], median: f64) -> f64 {
    (0..10)
        .map(|_| {
            let cancelled = OnceLock::new();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_secs_f64(median / 2000.0));
                    cancelled.set(Instant::now()).unwrap();
                });
                let result = vectors.search(connection, query, 10, &|| cancelled.get().is_some());
                match result {
                    Err(Error::Cancelled) => milliseconds(*cancelled.get().unwrap()),
                    // It was done before the stop came.
                    Ok(_) => 0.0,
                    Err(error) => panic!("{error}"),
                }
            })
        })
        .fold(0.0, f64::max)
}

fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// The most memory this program has used. On Windows, read it from outside.
fn peak_memory() -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))?;
            let kilobytes: u64 = line.trim().strip_suffix(" kB")?.parse().ok()?;
            Some(format!(", memory {} MB", kilobytes * 1024 / 1_000_000))
        })
        .unwrap_or_default()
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
}
