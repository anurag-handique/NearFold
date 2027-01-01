//! Times a scan, a rescan, some searches, storage totals and finding copies on a folder made by `nearfold-corpus`.
//!
//! cargo run --release -p nearfold-core --example measure -- C:\path\to\corpus
//!
//! The index goes in a temporary folder and is removed at the end.

use nearfold_core::{Engine, JobState, Result, ScanJob, SearchQuery, Sort, SystemFolders};
use std::path::Path;
use std::time::{Duration, Instant};

const REPEATS: usize = 30;

fn main() -> Result<()> {
    let folder = std::env::args_os().nth(1).expect("give the folder to scan");
    let data = tempfile::tempdir()?;
    let engine = Engine::open(data.path(), SystemFolders::default())?;
    let root = engine.with(|index| index.add_root(Path::new(&folder)))?;

    for name in ["first scan", "rescan 1", "rescan 2", "rescan 3"] {
        let started = Instant::now();
        let job = engine.with(|index| index.start_scan(root.id))?;
        let job = wait(&engine, job.id)?;
        assert_eq!(job.state, JobState::Completed);
        println!(
            "{name}: {} files in {} ms",
            job.files_seen,
            started.elapsed().as_millis()
        );
    }
    let status = engine.with(|index| Ok(index.privacy_status()))?;
    println!("index: {:.1} MB", status.index_bytes as f64 / 1e6);

    let text = |text: &str| SearchQuery {
        text: text.into(),
        ..Default::default()
    };
    let searches = [
        ("one letter, 'e'", text("e")),
        ("two letters, 'in'", text("in")),
        ("word, 'budget'", text("budget")),
        ("two words, 'budget report'", text("budget report")),
        ("exact, 'invoice'", text("invoice")),
        ("no match, 'qqqq'", text("qqqq")),
        (
            "everything, newest first",
            SearchQuery {
                sort: Sort::Modified,
                descending: true,
                ..Default::default()
            },
        ),
        (
            "word, type, size and date",
            SearchQuery {
                extensions: vec!["txt".into(), "md".into()],
                min_size: Some(500),
                modified_after_ms: Some(1_600_000_000_000),
                ..text("budget")
            },
        ),
    ];
    for (name, query) in searches {
        let mut times = Vec::new();
        let mut found = 0;
        for _ in 0..REPEATS {
            let started = Instant::now();
            found = engine.with(|index| index.search_files(&query))?.items.len();
            times.push(started.elapsed());
        }
        times.sort_unstable();
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        println!(
            "{name}: first page of {found}, median {:.1} ms, slowest {:.1} ms",
            ms(times[REPEATS / 2]),
            ms(times[REPEATS - 1]),
        );
    }

    let mut times = Vec::new();
    for _ in 0..REPEATS {
        let started = Instant::now();
        engine.storage_summary()?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_unstable_by(f64::total_cmp);
    println!(
        "storage totals: median {:.1} ms, slowest {:.1} ms",
        times[REPEATS / 2],
        times[REPEATS - 1]
    );
    let mut times = Vec::new();
    for _ in 0..REPEATS {
        let started = Instant::now();
        engine.with(|index| index.file_dates())?;
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_unstable_by(f64::total_cmp);
    println!(
        "files by date: median {:.1} ms, slowest {:.1} ms",
        times[REPEATS / 2],
        times[REPEATS - 1]
    );
    for name in ["finding copies", "finding copies again"] {
        let started = Instant::now();
        let job = engine.with(|index| index.find_duplicates())?;
        let job = wait(&engine, job.id)?;
        assert_eq!(job.state, JobState::Completed);
        println!(
            "{name}: {} files compared, {:.1} MB read, {} ms",
            job.files_seen,
            job.bytes_seen as f64 / 1e6,
            started.elapsed().as_millis()
        );
    }
    let started = Instant::now();
    let summary = engine.with(|index| index.duplicate_summary())?;
    let summed = started.elapsed().as_millis();
    let started = Instant::now();
    engine.with(|index| index.list_duplicate_groups(None))?;
    println!(
        "copies: {} groups, summary {summed} ms, first page {} ms",
        summary.groups,
        started.elapsed().as_millis()
    );

    drop(engine);
    let started = Instant::now();
    let engine = Engine::open(data.path(), SystemFolders::default())?;
    engine.with(|index| index.list_roots())?;
    println!(
        "opening the index and listing folders: {} ms",
        started.elapsed().as_millis()
    );
    let started = Instant::now();
    engine.with(|index| index.remove_root(root.id))?;
    println!(
        "removing the folder from the index: {} ms",
        started.elapsed().as_millis()
    );
    Ok(())
}

fn wait(engine: &Engine, job: i64) -> Result<ScanJob> {
    loop {
        let job = engine.with(|index| index.scan_job(job))?;
        if !matches!(
            job.state,
            JobState::Queued | JobState::Running | JobState::Paused
        ) {
            return Ok(job);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
