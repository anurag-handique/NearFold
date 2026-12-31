//! ARC-03: takes files out of a ZIP, into a new folder that the person chose, after they saw the plan.
//!
//! The ZIP is opened and unpacked only in the separate process that reads documents. It is told which items by
//! number and sends their bytes; this writes them, with `nearfold_zip_read::Writer`, which never replaces,
//! follows or runs anything.

use crate::archive;
use crate::copies::Peek;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode, Result};
use crate::opening::Launcher;
use crate::platform;
use crate::policy;
use crate::scanner::lock;
use crate::texts::DocumentReader;
use crate::types::ArchiveItem;
use nearfold_extract_office::{Reason, ZipEntry};
use nearfold_zip_read::{Failure, Mark, Plan, Problem, Start, Writer, plan_listed};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The most items named in a plan or a report. All of them are counted.
const NAMED: usize = 100;
/// The most that is unpacked at once.
const MOST: u64 = 64 << 30;

/// Part of an item, as a [`DocumentReader`] hands it over.
pub enum Unpacked {
    /// The number of the item, from 0, and its next bytes.
    Bytes(usize, Vec<u8>),
    /// The item is complete, or what came of it is worthless.
    End(usize, bool),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedItem {
    pub name: String,
    /// A fixed word, such as `exists`.
    pub reason: &'static str,
}

/// What approving would do. Nothing has happened yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractPlan {
    pub id: i64,
    /// The new folder.
    pub folder: String,
    pub files: i64,
    pub size: i64,
    /// Left out, the first of them named.
    pub skipped: Vec<SkippedItem>,
    pub skipped_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractReport {
    pub folder: String,
    /// Files written completely.
    pub files: i64,
    pub failed: Vec<SkippedItem>,
    pub failed_count: i64,
    /// Files that could not get the internet mark of the ZIP.
    pub unmarked: i64,
    /// Why it ended early: `cancelled`, `disk_full` or another fixed word.
    pub stopped: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractProgress {
    pub bytes: u64,
    pub total: u64,
}

struct Draft {
    plan: Plan,
    peek: Peek,
}

#[derive(Default)]
pub(crate) struct Extraction {
    /// The number of the last plan, and the plan until it is used.
    draft: Mutex<(i64, Option<Draft>)>,
    running: Mutex<Option<Arc<AtomicBool>>>,
    bytes: AtomicU64,
    total: AtomicU64,
    /// Where the last one went.
    last: Mutex<Option<PathBuf>>,
}

impl Extraction {
    pub fn cancel(&self) {
        if let Some(stop) = &*lock(&self.running) {
            stop.store(true, Ordering::Release);
        }
    }
}

impl Engine {
    /// Says what extracting `chosen` of the ZIP file `id` into a new folder inside `into` would do. `chosen`
    /// holds paths as they are shown inside the ZIP; a folder stands for everything in it, and none at all
    /// for everything. `into` comes from the system's folder picker, never from the interface.
    pub fn plan_extract(&self, id: i64, chosen: &[String], into: &Path) -> Result<ExtractPlan> {
        let (reader, peek, name) = self.archive_source(id)?;
        let into = self.check_destination(into)?;
        let folder = new_folder(&into, &name)?;
        let file = peek.open().map_err(|_| changed())?;
        let mut items = Vec::new();
        reader
            .list(&name, &file, &AtomicBool::new(false), &mut |item| {
                items.push(item)
            })
            .map_err(|_| Error::new(ErrorCode::Unavailable, "The ZIP file could not be listed."))?;
        if !peek.unchanged(&file) {
            return Err(changed());
        }
        let wanted: Vec<Vec<&str>> = chosen
            .iter()
            .map(|path| archive::parts(path).collect())
            .collect();
        let shown: Vec<Vec<String>> = items
            .iter()
            .map(|item| archive::parts(&item.name).map(archive::clean).collect())
            .collect();
        let chosen = |number: usize, _: &ZipEntry| {
            wanted.is_empty()
                || wanted.iter().any(|path| {
                    shown[number].len() >= path.len()
                        && shown[number].iter().zip(path).all(|(a, b)| a == b)
                })
        };
        let entries = items.iter().map(entry).collect();
        let plan = plan_listed(entries, &folder, MOST, &|| false, &chosen).map_err(|_| {
            Error::new(
                ErrorCode::InvalidInput,
                "These files are too large to extract at once.",
            )
        })?;
        if plan.items.is_empty() {
            return Err(Error::invalid("Nothing is chosen."));
        }
        let left_out: Vec<_> = plan
            .items
            .iter()
            .filter(|item| item.problem.is_some())
            .collect();
        let mut last = lock(&self.extraction().draft);
        let shown_plan = ExtractPlan {
            id: last.0 + 1,
            folder: platform::display_path(&plan.folder),
            files: plan
                .items
                .iter()
                .filter(|item| item.problem.is_none() && !item.folder)
                .count() as i64,
            size: plan.size.try_into().unwrap_or(i64::MAX),
            skipped: left_out
                .iter()
                .take(NAMED)
                .map(|item| SkippedItem {
                    name: shown[item.number].join("/"),
                    reason: item.problem.map_or("unreadable", word),
                })
                .collect(),
            skipped_count: left_out.len() as i64,
        };
        *last = (shown_plan.id, Some(Draft { plan, peek }));
        Ok(shown_plan)
    }

    /// Writes what the plan says. Blocks until done, so call it from a background thread.
    pub fn approve_extract(&self, id: i64) -> Result<ExtractReport> {
        let state = self.extraction();
        let stop = Arc::new(AtomicBool::new(false));
        let Draft { plan, peek } = {
            let mut running = lock(&state.running);
            if running.is_some() {
                return Err(Error::new(
                    ErrorCode::AlreadyRunning,
                    "Files are still being extracted.",
                ));
            }
            let mut last = lock(&state.draft);
            let draft = Some(last.0)
                .filter(|last| *last == id)
                .and_then(|_| last.1.take())
                .ok_or_else(|| Error::new(ErrorCode::NotFound, "Make the plan again."))?;
            *running = Some(Arc::clone(&stop));
            draft
        };
        state.bytes.store(0, Ordering::Relaxed);
        state.total.store(plan.size, Ordering::Relaxed);
        let report = self.extract(&plan, &peek, &stop);
        *lock(&state.running) = None;
        if report.is_ok() {
            *lock(&state.last) = Some(plan.folder.clone());
            self.scan_new(&plan.folder);
        }
        report
    }

    pub fn cancel_extract(&self) {
        self.extraction().cancel();
    }

    /// `None` when nothing is being extracted.
    pub fn extract_progress(&self) -> Option<ExtractProgress> {
        let state = self.extraction();
        lock(&state.running).as_ref()?;
        Some(ExtractProgress {
            bytes: state.bytes.load(Ordering::Relaxed),
            total: state.total.load(Ordering::Relaxed),
        })
    }

    /// Shows the folder that the last extraction made.
    pub fn reveal_extracted(&self, launcher: &dyn Launcher) -> Result<()> {
        let folder = lock(&self.extraction().last)
            .clone()
            .filter(|folder| folder.is_dir())
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is no longer there."))?;
        Ok(launcher.reveal(&folder)?)
    }

    fn extract(&self, plan: &Plan, peek: &Peek, stop: &AtomicBool) -> Result<ExtractReport> {
        let reader = self.with(|index| {
            index
                .documents()
                .cloned()
                .ok_or_else(|| Error::invalid("ZIP files cannot be read."))
        })?;
        let file = peek.open().map_err(|_| changed())?;
        let mark = Mark::of(&peek.path());
        let mut writer = Writer::begin(plan, mark.as_ref()).map_err(|_| {
            Error::new(
                ErrorCode::NotAllowed,
                "The new folder could not be made. Choose another place.",
            )
        })?;
        let mut full = false;
        // Folders, and what is left out, need no bytes.
        for item in plan
            .items
            .iter()
            .filter(|item| item.folder || item.problem.is_some())
        {
            if writer.start(item.number) == Start::Stop {
                full = true;
                stop.store(true, Ordering::Release);
                break;
            }
        }
        let numbers: Vec<usize> = plan
            .items
            .iter()
            .filter(|item| !item.folder && item.problem.is_none())
            .map(|item| item.number)
            .collect();
        // The item whose bytes are coming, and whether they are being written.
        let mut current: Option<(usize, bool)> = None;
        let state = self.extraction();
        let mut take = |part: Unpacked| {
            let number = match &part {
                Unpacked::Bytes(number, _) | Unpacked::End(number, _) => *number,
            };
            let going = match current {
                Some((open, going)) if open == number => going,
                _ => {
                    let start = writer.start(number);
                    if start == Start::Stop {
                        full = true;
                        stop.store(true, Ordering::Release);
                    }
                    current = Some((number, start == Start::Go));
                    start == Start::Go
                }
            };
            match part {
                Unpacked::Bytes(_, bytes) if going => {
                    if let Err(failure) = writer.write(&bytes) {
                        writer.end(Err(failure));
                        current = Some((number, false));
                        if failure == Failure::DiskFull {
                            full = true;
                            stop.store(true, Ordering::Release);
                        }
                    }
                    state.bytes.store(writer.bytes(), Ordering::Relaxed);
                }
                Unpacked::Bytes(..) => {}
                Unpacked::End(_, whole) => {
                    if going {
                        writer.end(if whole {
                            Ok(())
                        } else {
                            Err(Failure::Zip(Reason::Damaged))
                        });
                    }
                    current = None;
                }
            }
        };
        let read = if stop.load(Ordering::Acquire) || numbers.is_empty() {
            Ok(())
        } else {
            reader.unpack(&file, &numbers, plan.size, stop, &mut take)
        };
        let unchanged = peek.unchanged(&file);
        let report = writer.finish(None);
        let stopped = if full {
            Some("disk_full")
        } else if stop.load(Ordering::Acquire) {
            Some("cancelled")
        } else if !unchanged {
            Some("changed")
        } else {
            read.err()
        };
        let name = |number: usize| {
            plan.items
                .iter()
                .find(|item| item.number == number)
                .map_or_else(String::new, |item| item.path.clone())
        };
        let folders = plan
            .items
            .iter()
            .filter(|item| item.folder)
            .map(|item| item.number)
            .collect::<Vec<_>>();
        Ok(ExtractReport {
            folder: platform::display_path(&plan.folder),
            files: report
                .written
                .iter()
                .filter(|number| !folders.contains(number))
                .count() as i64,
            failed: report
                .failed
                .iter()
                .take(NAMED)
                .map(|&(number, failure)| SkippedItem {
                    name: name(number),
                    reason: match failure {
                        Failure::Problem(problem) => word(problem),
                        Failure::Zip(_) => "damaged",
                        Failure::NotWritten => "not_written",
                        Failure::DiskFull => "disk_full",
                    },
                })
                .collect(),
            failed_count: report.failed.len() as i64,
            unmarked: report.unmarked as i64,
            stopped,
        })
    }

    fn archive_source(&self, id: i64) -> Result<(Arc<dyn DocumentReader>, Peek, String)> {
        self.with(|index| {
            let file = index.get_file(id)?;
            let reader = index
                .documents()
                .filter(|reader| file.archive && reader.unpacks(&file.file.name))
                .ok_or_else(|| Error::invalid("This file cannot be extracted."))?;
            Ok((Arc::clone(reader), index.peek(id)?, file.file.name))
        })
    }

    /// The true path of the folder, if files may be written there.
    fn check_destination(&self, into: &Path) -> Result<PathBuf> {
        let into = std::fs::canonicalize(into)
            .map_err(|_| Error::new(ErrorCode::Unavailable, "That folder cannot be used."))?;
        let refused = |message| Err(Error::new(ErrorCode::NotAllowed, message));
        if policy::is_same_or_inside(&into, self.data()) {
            return refused("Choose a folder outside Nearfold's own folder.");
        }
        if self
            .system()
            .0
            .iter()
            .any(|folder| policy::is_same_or_inside(&into, folder))
        {
            return refused("Choose a folder outside the system's folders.");
        }
        if self
            .only()
            .is_some_and(|only| !policy::is_same_or_inside(&into, only))
        {
            return refused(
                "This version of Nearfold can only write inside its own folder of made-up files.",
            );
        }
        Ok(into)
    }

    /// So that what was extracted into an approved folder can be found.
    fn scan_new(&self, folder: &Path) {
        let _ = self.with(|index| {
            let roots = index.list_roots()?;
            let inside = roots
                .iter()
                .find(|root| policy::is_same_or_inside(folder, Path::new(&root.display_path)));
            if let Some(root) = inside {
                index.start_scan(root.id)?;
            }
            Ok(())
        });
    }
}

fn changed() -> Error {
    Error::new(
        ErrorCode::Unavailable,
        "The ZIP file has changed. Scan its folder, then try again.",
    )
}

/// A name in `into` that nothing has yet, made from the name of the ZIP.
fn new_folder(into: &Path, zip: &str) -> Result<PathBuf> {
    let stem = zip.rsplit_once('.').map_or(zip, |(stem, _)| stem);
    let stem = stem.trim_end_matches(['.', ' ']);
    let stem = if stem.is_empty() { "Extracted" } else { stem };
    (1..100)
        .map(|number| match number {
            1 => into.join(stem),
            more => into.join(format!("{stem} ({more})")),
        })
        .find(|path| {
            std::fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
        })
        .ok_or_else(|| Error::invalid("Choose another place: too many folders have this name."))
}

fn entry(item: &ArchiveItem) -> ZipEntry {
    ZipEntry {
        name: item.name.clone(),
        size: item.size.try_into().unwrap_or(0),
        packed: 0,
        modified: None,
        utc: false,
        folder: item.folder,
        encrypted: item.encrypted,
        nested: item.nested,
        link: item.link,
        unsafe_name: item.unsafe_name,
    }
}

fn word(problem: Problem) -> &'static str {
    match problem {
        Problem::UnsafeName => "unsafe_name",
        Problem::Link => "link",
        Problem::Password => "password",
        Problem::SameName => "same_name",
        Problem::Exists => "exists",
        Problem::Blocked => "blocked",
        Problem::TooLong => "too_long",
    }
}
