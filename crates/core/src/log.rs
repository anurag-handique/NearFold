//! The local log. Entries are fixed kinds of event, not free text, so file contents and search
//! text cannot be written by accident. Paths are hidden unless the person turns that off.

use crate::error::ErrorCode;
use crate::platform;
use crate::types::JobKind;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The log is renamed and started again at this size, so at most two files exist.
const MAX_BYTES: u64 = 1024 * 1024;

pub enum Event<'a> {
    Opened,
    RootAdded {
        root: i64,
        path: &'a str,
    },
    RootRemoved {
        root: i64,
    },
    ScanStarted {
        job: i64,
        root: i64,
    },
    ScanEnded {
        job: i64,
        state: &'static str,
        files: i64,
        skipped: i64,
        ms: u128,
    },
    Skipped {
        job: i64,
        reason: &'static str,
        path: &'a str,
    },
    Failed {
        code: ErrorCode,
    },
    WorkStarted {
        kind: JobKind,
        job: i64,
    },
    WorkEnded {
        kind: JobKind,
        job: i64,
        state: &'static str,
        files: i64,
        skipped: i64,
        ms: u128,
    },
    IndexDeleted,
    IndexRebuilt,
}

fn label(kind: JobKind) -> &'static str {
    match kind {
        JobKind::Scan => "scan",
        JobKind::Copies => "finding copies",
        JobKind::Texts => "reading documents",
        JobKind::Meaning => "preparing search by meaning",
        JobKind::Moves => "moving files",
    }
}

pub struct Log {
    path: PathBuf,
    redact: AtomicBool,
    file: Mutex<Option<File>>,
}

impl Log {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            redact: AtomicBool::new(true),
            file: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set_redact(&self, redact: bool) {
        self.redact.store(redact, Ordering::Relaxed);
    }

    /// Never fails: a full disk must not stop a scan because of its log.
    pub fn write(&self, event: Event<'_>) {
        let path = |path: &str| {
            if self.redact.load(Ordering::Relaxed) {
                "<hidden>".to_owned()
            } else {
                format!("{path:?}")
            }
        };
        let text = match event {
            Event::Opened => "index opened".into(),
            Event::RootAdded { root, path: at } => format!("folder {root} added {}", path(at)),
            Event::RootRemoved { root } => format!("folder {root} removed"),
            Event::ScanStarted { job, root } => format!("scan {job} of folder {root} started"),
            Event::ScanEnded {
                job,
                state,
                files,
                skipped,
                ms,
            } => format!("scan {job} {state}: {files} files, {skipped} skipped, {ms} ms"),
            Event::Skipped {
                job,
                reason,
                path: at,
            } => format!("scan {job} skipped {reason} {}", path(at)),
            Event::Failed { code } => format!("error {code:?}"),
            Event::WorkStarted { kind, job } => format!("{} {job} started", label(kind)),
            Event::WorkEnded {
                kind,
                job,
                state,
                files,
                skipped,
                ms,
            } => format!(
                "{} {job} {state}: {files} files, {skipped} skipped, {ms} ms",
                label(kind)
            ),
            Event::IndexDeleted => "index deleted".into(),
            Event::IndexRebuilt => "index rebuilt".into(),
        };
        let mut file = self
            .file
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if file
            .as_ref()
            .and_then(|file| file.metadata().ok())
            .is_some_and(|metadata| metadata.len() > MAX_BYTES)
        {
            *file = None;
            let _ = fs::rename(&self.path, self.path.with_extension("old.log"));
        }
        if file.is_none() {
            *file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .ok();
        }
        if let Some(file) = file.as_mut() {
            let _ = writeln!(file, "{} {text}", platform::now_ns() / 1_000_000);
        }
    }
}
