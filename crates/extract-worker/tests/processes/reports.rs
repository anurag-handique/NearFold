//! Crashes each program of the chain while it holds a marked document, and looks for the mark in the
//! crash reports of Windows. Controls crash without protection: only if Windows makes a report of
//! those does the absence of the others mean anything.

use super::{chain, prepare};
use crate::common::*;
use neofile_extract_worker::protocol::{Failure, Kind, Limits, PageProblem, PdfLimits, Place};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{Duration, Instant};
use std::{env, hint, thread};

/// Joined at run time, so that the program file itself does not contain it.
fn mark(who: &str) -> String {
    ["Quillfeather", "Inkwell", who].join("-")
}

pub fn play_control() {
    crash("control", &env::args().nth(1).unwrap())
}

pub fn crash(who: &str, how: &str) -> ! {
    // Many copies, on the heap and on the stack, so that even a small report would hold one.
    let heap = hint::black_box(mark(who).repeat(1000));
    let mut stack = [0_u8; 4096];
    stack.copy_from_slice(&heap.as_bytes()[..4096]);
    hint::black_box(&stack);
    if how == "address" {
        #[allow(unsafe_code)]
        // SAFETY: none. Reading an address that does not exist is the point.
        unsafe {
            hint::black_box(hint::black_box(16 as *const u8).read_volatile());
        }
    }
    hint::black_box((&heap, &stack));
    process::abort()
}

pub fn run() {
    report_names_are_read();
    let folder = folder();
    let folder = folder.path();
    prepare(folder);
    let watch = Watch::start();

    let limits = Limits {
        memory_bytes: 48 << 20,
        pdf: PdfLimits {
            memory_bytes: 64 << 20,
            ..PdfLimits::default()
        },
        ..Limits::default()
    };
    let mut extractor = chain(folder, limits);

    // The worker runs out of memory with the mark all through it.
    let marked = format!("{} \u{e9} ", mark("worker"));
    let mut bytes = Vec::new();
    while bytes.len() < 30 << 20 {
        // One byte for the accented letter, so that the text has to be decoded.
        bytes.extend(marked.chars().map(|letter| letter as u8));
    }
    let (result, items) = read(&mut extractor, &file(&bytes), Kind::Text);
    assert_eq!(result, Err(Failure::Crashed));
    assert!(!format!("{result:?} {items:?}").contains(&mark("worker")));

    // The PDF reader runs out of memory on the second page.
    let document = bomb(&mark("reader"), 128 << 20);
    let (result, items) = read(&mut extractor, &file(&document), Kind::Pdf);
    assert_eq!(result.unwrap().incomplete, 1);
    assert!(text(&items).contains(&mark("reader")));
    assert!(!format!("{items:?}").contains(&mark("reader")));

    for how in ["abort", "address"] {
        fs::write(folder.join("how"), how).unwrap();
        let (result, items) = read(&mut extractor, &fixture("scan.pdf"), Kind::Pdf);
        assert!(result.unwrap().incomplete > 0);
        assert!(items.iter().any(|item| matches!(
            place_of(item),
            Place::Page {
                problem: Some(PageProblem::OcrFailed),
                ..
            }
        )));
    }
    watch.check(folder);
}

/// The folders where Windows puts crash reports. Elsewhere there is nothing to look at.
struct Watch {
    folders: Vec<PathBuf>,
    before: Vec<PathBuf>,
}

/// A machine that is thrown away afterwards. Its settings may be changed.
fn disposable() -> bool {
    env::var_os("GITHUB_ACTIONS").is_some()
}

impl Watch {
    fn start() -> Self {
        let mut folders = Vec::new();
        if cfg!(windows) {
            if disposable() {
                // Complete copies of the memory of anything that crashes.
                let key = r"HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps";
                let _ = Command::new("reg")
                    .args([
                        "add",
                        key,
                        "/v",
                        "DumpType",
                        "/t",
                        "REG_DWORD",
                        "/d",
                        "2",
                        "/f",
                    ])
                    .status();
            }
            for (variable, rest) in [
                ("LOCALAPPDATA", r"Microsoft\Windows\WER"),
                ("ProgramData", r"Microsoft\Windows\WER"),
                ("LOCALAPPDATA", "CrashDumps"),
            ] {
                folders.push(Path::new(&env::var_os(variable).unwrap()).join(rest));
            }
        }
        let mut before = Vec::new();
        folders.iter().for_each(|folder| files(folder, &mut before));
        Self { folders, before }
    }

    fn check(&self, folder: &Path) {
        if !cfg!(windows) {
            return;
        }
        // Last, so that when their reports are there, those of the earlier crashes would be too.
        let controls = ["abort", "address"].map(|how| {
            let name = format!("neofile-control-{how}");
            let copy = super::own_copy(folder, &name);
            assert!(!Command::new(copy).arg(how).status().unwrap().success());
            name
        });
        let reported = |control: &String| {
            self.new_files().iter().any(|file| {
                names(file, control) && (!disposable() || holds(file, &mark("control")))
            })
        };
        let end = Instant::now() + Duration::from_secs(60);
        while !controls.iter().all(reported) && Instant::now() < end {
            thread::sleep(Duration::from_secs(1));
        }
        let proven = controls.iter().all(reported);
        assert!(
            proven || !disposable(),
            "no report of the controls, so this proves nothing: {:?}",
            self.new_files()
        );
        if !proven {
            println!("Windows made no report of the controls either: reports are off here");
        }
        for file in self.new_files() {
            for program in ["neofile-extract", "neofile-test-ocr"] {
                assert!(!names(&file, program), "{} was made", file.display());
                // Also when the report itself cannot be read.
                let folder = file.to_string_lossy().to_lowercase();
                assert!(
                    !folder.contains(&program[..SHORTENED.min(program.len())]),
                    "{folder} was made"
                );
            }
            for who in ["worker", "reader", "tesseract"] {
                assert!(!holds(&file, &mark(who)), "{} holds text", file.display());
            }
        }
    }

    fn new_files(&self) -> Vec<PathBuf> {
        let mut now = Vec::new();
        self.folders
            .iter()
            .for_each(|folder| files(folder, &mut now));
        now.retain(|path| !self.before.contains(path));
        now
    }
}

fn files(folder: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files(&entry.path(), into),
            _ => into.push(entry.path()),
        }
    }
}

/// Windows shortens a program's name to this many letters in the name of a report's folder.
const SHORTENED: usize = 16;

/// Whether a file is about this program. A dump has the whole name; a report has it only inside.
fn names(path: &Path, program: &str) -> bool {
    path.to_string_lossy().to_lowercase().contains(program)
        || reported_program(path).is_some_and(|name| name.contains(program))
}

/// The program that a `Report.wer` is about. The file is UTF-16 with a mark at its start.
fn reported_program(path: &Path) -> Option<String> {
    if path.extension()? != "wer" {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let wide: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&wide)
        .lines()
        .find_map(|line| line.strip_prefix("Sig[0].Value="))
        .map(str::to_lowercase)
}

/// Runs everywhere, because a mistake here would hide a report on Windows.
fn report_names_are_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Report.wer");
    let report = "\u{feff}Version=1\r\nSig[0].Name=Application Name\r\n\
        Sig[0].Value=Neofile-Control-Abort.exe\r\nAppPath=C:\\neofile-extract-pdf\\a.exe\r\n";
    let bytes: Vec<u8> = report.encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs::write(&path, bytes).unwrap();
    assert!(names(&path, "neofile-control-abort"));
    assert!(!names(&path, "neofile-control-address"));
    assert!(!names(&path, "neofile-extract-pdf"));
}

/// Whether a file holds the mark, as UTF-8 or as Windows' own UTF-16.
fn holds(path: &Path, mark: &str) -> bool {
    let bytes = fs::read(path).unwrap_or_default();
    let wide: Vec<u8> = mark.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [mark.as_bytes(), &wide]
        .iter()
        .any(|mark| bytes.windows(mark.len()).any(|window| window == *mark))
}
