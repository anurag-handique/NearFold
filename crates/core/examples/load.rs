//! Shows how much each performance mode asks of the PC, on a folder made by `nearfold-corpus`.
//!
//! cargo run --release -p nearfold-core --example load -- C:\path\to\corpus eco
//!
//! For each round it uses a new index in a temporary folder. The times depend on what the system still has
//! in memory, so run it once before noting any numbers.

use nearfold_core::{Engine, JobState, Result, SearchQuery, SystemFolders};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const BUSY: Duration = Duration::from_secs(2);

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let folder = arguments.next().expect("give the folder to scan");
    let mode = arguments.next().expect("give a mode");
    let mode = mode.to_str().expect("a mode is plain text");
    let folder = Path::new(&folder);

    let (_data, engine, root) = prepare(folder, mode)?;
    println!("begin scan");
    let started = Instant::now();
    let job = engine.with(|index| index.start_scan(root))?;
    let searches = search_until_done(&engine, job.id)?;
    println!("end scan: {} ms, {searches}", started.elapsed().as_millis());
    println!("begin copies");
    let started = Instant::now();
    let job = engine.with(|index| index.find_duplicates())?;
    let searches = search_until_done(&engine, job.id)?;
    println!(
        "end copies: {} ms, {searches}",
        started.elapsed().as_millis()
    );
    drop(engine);

    // Another program that uses every core: how much of its speed does it keep?
    let alone = spin();
    let (_data, engine, root) = prepare(folder, mode)?;
    let job = engine.with(|index| index.start_scan(root))?;
    search_until_done(&engine, job.id)?;
    let job = engine.with(|index| index.find_duplicates())?;
    let together = spin();
    let still = engine.with(|index| index.scan_job(job.id))?.state;
    println!(
        "another busy program keeps {:.0}% of its speed (job {still:?} at the end)",
        together as f64 / alone as f64 * 100.0
    );
    Ok(())
}

fn prepare(folder: &Path, mode: &str) -> Result<(tempfile::TempDir, Engine, i64)> {
    let data = tempfile::tempdir()?;
    let engine = Engine::open(data.path(), SystemFolders::default())?;
    engine.with(|index| index.set_setting("performance.mode", mode))?;
    let root = engine.with(|index| index.add_root(folder))?.id;
    Ok((data, engine, root))
}

/// Searches twenty times a second, as a person who types would, and says how long the answers took.
fn search_until_done(engine: &Engine, job: i64) -> Result<String> {
    let query = SearchQuery {
        text: "budget".into(),
        ..Default::default()
    };
    let mut times = Vec::new();
    while matches!(
        engine.with(|index| index.scan_job(job))?.state,
        JobState::Queued | JobState::Running
    ) {
        let started = Instant::now();
        engine.with(|index| index.search_files(&query))?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_millis(50));
    }
    times.sort_unstable_by(f64::total_cmp);
    Ok(format!(
        "searches: median {:.1} ms, slowest {:.1} ms",
        times[times.len() / 2],
        times[times.len() - 1]
    ))
}

/// Work done by one busy thread for each core in a fixed time.
fn spin() -> u64 {
    let stop = AtomicBool::new(false);
    let total = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            scope.spawn(|| {
                let mut value = 1_u64;
                let mut rounds = 0;
                while !stop.load(Ordering::Relaxed) {
                    for _ in 0..10_000 {
                        value = std::hint::black_box(value.wrapping_mul(31).rotate_left(7) + 1);
                    }
                    rounds += 1;
                }
                total.fetch_add(rounds, Ordering::Relaxed);
            });
        }
        std::thread::sleep(BUSY);
        stop.store(true, Ordering::Relaxed);
    });
    total.into_inner()
}
