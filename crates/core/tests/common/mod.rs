#![allow(dead_code)] // Each test file uses a different part.

use nearfold_core::{Engine, FileRow, JobState, Root, ScanJob, SearchQuery, SystemFolders};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tempfile::TempDir;

/// A data folder and a separate folder of files to scan, both temporary.
pub struct Setup {
    // Before `temp`: Windows cannot delete the folder while the index in it is still open.
    pub engine: Engine,
    pub temp: TempDir,
    pub files: PathBuf,
}

impl Setup {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("files");
        fs::create_dir(&files).unwrap();
        let engine = open(temp.path());
        Self {
            temp,
            engine,
            files,
        }
    }

    pub fn with_corpus(count: usize) -> Self {
        let setup = Self::new();
        nearfold_corpus::generate(&setup.files, count, 1).unwrap();
        setup
    }

    pub fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.files.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    pub fn add(&self) -> Root {
        self.engine
            .with(|index| index.add_root(&self.files))
            .unwrap()
    }

    pub fn scan(&self, root: &Root) -> ScanJob {
        let job = self.engine.with(|index| index.start_scan(root.id)).unwrap();
        wait(&self.engine, job.id)
    }

    pub fn names(&self, text: &str) -> Vec<String> {
        let mut names: Vec<String> = self.find(text).into_iter().map(|row| row.name).collect();
        names.sort();
        names
    }

    pub fn find(&self, text: &str) -> Vec<FileRow> {
        find(
            &self.engine,
            &SearchQuery {
                text: text.into(),
                ..Default::default()
            },
        )
    }

    pub fn reasons(&self, job: &ScanJob) -> Vec<(String, String)> {
        let page = self
            .engine
            .with(|index| index.list_scan_errors(job.id, None))
            .unwrap();
        page.items
            .into_iter()
            .map(|error| (error.reason, error.path))
            .collect()
    }
}

pub fn open(temp: &Path) -> Engine {
    Engine::open(&temp.join("data"), SystemFolders::default()).unwrap()
}

pub fn wait(engine: &Engine, job: i64) -> ScanJob {
    let started = Instant::now();
    loop {
        let job = engine.with(|index| index.scan_job(job)).unwrap();
        if !matches!(
            job.state,
            JobState::Queued | JobState::Running | JobState::Paused
        ) {
            return job;
        }
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "the scan did not end"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Every result, page by page.
pub fn find(engine: &Engine, query: &SearchQuery) -> Vec<FileRow> {
    let mut query = query.clone();
    let mut rows = Vec::new();
    loop {
        let page = engine.with(|index| index.search_files(&query)).unwrap();
        rows.extend(page.items);
        match page.next_cursor {
            Some(cursor) => query.cursor = Some(cursor),
            None => return rows,
        }
    }
}

/// Folder and name, with size and modified time in milliseconds.
pub type Listing = BTreeMap<(String, String), (i64, Option<i64>)>;

pub fn indexed(engine: &Engine) -> Listing {
    let query = SearchQuery {
        limit: Some(500),
        ..Default::default()
    };
    let rows = find(engine, &query);
    let count = rows.len();
    let listing: Listing = rows
        .into_iter()
        .map(|row| ((row.display_folder, row.name), (row.size, row.modified_ms)))
        .collect();
    assert_eq!(listing.len(), count, "a file was listed twice");
    listing
}

/// What is really there, read without following links. The scan's own rules do not apply here.
pub fn on_disk(folder: &Path) -> Listing {
    walk(folder)
        .into_iter()
        .map(|path| {
            let info = fs::symlink_metadata(&path).unwrap();
            let place = (display(path.parent().unwrap()), name(&path));
            (
                place,
                (info.len() as i64, Some(ms(info.modified().unwrap()))),
            )
        })
        .collect()
}

/// Everything about the files that must never change: path, content and modified time.
pub fn snapshot(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    walk(folder)
        .into_iter()
        .map(|path| {
            let state = (
                fs::read(&path).unwrap(),
                fs::metadata(&path).unwrap().modified().unwrap(),
            );
            (path, state)
        })
        .collect()
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let (mut files, mut waiting) = (Vec::new(), vec![folder.to_path_buf()]);
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            let info = fs::symlink_metadata(&path).unwrap();
            if info.is_dir() {
                waiting.push(path);
            } else if !info.is_symlink() {
                files.push(path);
            }
        }
    }
    files
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

pub fn display(path: &Path) -> String {
    let real = fs::canonicalize(path)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    real.strip_prefix(r"\\?\").unwrap_or(&real).to_owned()
}

fn ms(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos().div_euclid(1_000_000) as i64,
        Err(before) => -(before.duration().as_nanos().div_ceil(1_000_000) as i64),
    }
}

/// A link to a folder that needs no administrator rights: a junction on Windows.
pub fn link_folder(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let result = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Overwrites the pages that hold a table or index, leaving the rest of the file as it was.
pub fn damage(database: &Path, what: &str) {
    let connection = Connection::open(database).unwrap();
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let page: u32 = connection
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = ?1",
            [what],
            |row| row.get(0),
        )
        .unwrap();
    let size: u32 = connection
        .query_row("PRAGMA page_size", [], |row| row.get(0))
        .unwrap();
    drop(connection);
    let mut file = fs::File::options().write(true).open(database).unwrap();
    file.seek(SeekFrom::Start(u64::from(page - 1) * u64::from(size)))
        .unwrap();
    file.write_all(&vec![0x5a; size as usize]).unwrap();
}
