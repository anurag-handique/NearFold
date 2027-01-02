//! Crashes the worker and a stand-in for Tesseract on purpose, with a marked document, and looks for
//! the mark in temporary files and crash reports.
//!
//! This program has its own `main` because a copy of it plays Tesseract. A second copy, the control,
//! crashes without protection: only if Windows makes a report of that one does the absence of the
//! others mean anything.

mod common;

use common::*;
use neofile_extract_pdf::{Limits, Ocr, Options, Problem};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, hint, process, thread};

/// Joined at run time, so that the program file itself does not contain it.
fn mark(who: &str) -> String {
    ["Quillfeather", "Ledger", who].join("-")
}

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("stdin") => play_tesseract(),
        Some("control") => {
            let mark = mark("control");
            crash(&mark, &arguments[1]);
        }
        Some("run") => run_tests(),
        // `cargo test` passes options for the usual test program; none of them applies.
        _ => start_afresh(),
    }
}

/// Runs the tests in a new process with the error mode that Windows gives to an app started from the
/// desktop. Otherwise they could inherit one from Node or another tool, which already hides crashes.
fn start_afresh() {
    let mut command = Command::new(env::current_exe().unwrap());
    command.arg("run");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;
        command.creation_flags(CREATE_DEFAULT_ERROR_MODE);
    }
    let status = command.status().unwrap();
    process::exit(if status.success() { 0 } else { 1 });
}

/// Told what to do by a file in the language data folder.
fn play_tesseract() -> ! {
    let mut picture = Vec::new();
    io::stdin().read_to_end(&mut picture).unwrap();
    let data = env::args()
        .skip_while(|word| word != "--tessdata-dir")
        .nth(1);
    let how = fs::read_to_string(Path::new(&data.unwrap()).join("how")).unwrap();
    let mark = mark("tesseract");
    // The current folder and the system's temporary folder should both be the one that is deleted.
    fs::write("left-behind.txt", &mark).unwrap();
    fs::write(env::temp_dir().join("left-behind-too.txt"), &mark).unwrap();
    crash(&mark, &how)
}

fn crash(mark: &str, how: &str) -> ! {
    // Many copies, on the heap and on the stack, so that even a small report would hold one.
    let heap = hint::black_box(mark.repeat(1000));
    let mut stack = [0_u8; 4096];
    for (place, byte) in stack.iter_mut().zip(heap.bytes()) {
        *place = byte;
    }
    hint::black_box(&stack);
    match how {
        "memory" => {
            let mut hoard = Vec::new();
            loop {
                hoard.push(hint::black_box(vec![1_u8; 16 * 1024 * 1024]));
            }
        }
        "stack" => {
            hint::black_box(deeper(1));
        }
        "address" => {
            #[allow(unsafe_code)]
            // SAFETY: none. Reading an address that does not exist is the point.
            unsafe {
                hint::black_box(hint::black_box(16 as *const u8).read_volatile());
            }
        }
        _ => {}
    }
    hint::black_box((&heap, &stack));
    process::abort()
}

#[allow(unconditional_recursion)]
fn deeper(level: u64) -> u64 {
    let here = hint::black_box([level; 64]);
    deeper(hint::black_box(level + 1)) + here[5]
}

fn run_tests() {
    report_names_are_read();
    let folder = tempfile::tempdir().unwrap();
    let reports = Reports::watch(folder.path());
    let worker = install(folder.path());
    let program = folder
        .path()
        .join(format!("neofile-test-ocr{}", env::consts::EXE_SUFFIX));
    fs::copy(env::current_exe().unwrap(), &program).unwrap();
    let mut options = Options {
        picture: false,
        tables: false,
        small_picture: None,
        ocr: Some(Ocr {
            program,
            data: folder.path().to_owned(),
            temporary: folder.path().join("temporary"),
            languages: vec!["eng".into()],
        }),
        limits: Limits {
            ocr_memory_bytes: 256 * 1024 * 1024,
            ..Limits::default()
        },
    };

    // Tesseract crashes in every way.
    let scan = document(&[picture(first_extra(1))], &[bars(400, 560)]);
    for how in ["abort", "address", "stack", "memory"] {
        fs::write(folder.path().join("how"), how).unwrap();
        let started = Instant::now();
        let (result, pages) = read_with(&worker, &file(&scan), &options);
        assert_eq!(result, Ok(1), "{how}");
        assert_eq!(pages[0].problem, Some(Problem::OcrFailed), "{how}");
        assert!(started.elapsed() < Duration::from_secs(20), "{how}");
        nothing_left(folder.path());
    }

    // The worker crashes: page 1 holds the mark, page 2 unpacks to more than the memory limit.
    let marked = mark("worker");
    let mut objects = document_objects(&[text(&marked), text("")], &[]);
    objects[6] = stream("/Filter/RunLengthDecode", &[129, b' '].repeat(1_000_000));
    options.limits.memory_bytes = 64 * 1024 * 1024;
    let (result, pages) = read_with(&worker, &file(&pdf(&objects)), &options);
    assert_eq!(result, Ok(2));
    assert_eq!(pages[0].text, marked);
    assert_eq!(pages[1].problem, Some(Problem::Crashed));
    // What a log would show of it.
    assert!(!format!("{pages:?}").contains(&marked));
    nothing_left(folder.path());

    reports.check();
    println!("crash tests passed");
}

fn nothing_left(folder: &Path) {
    let left = fs::read_dir(folder.join("temporary")).unwrap();
    assert_eq!(left.count(), 0, "temporary files were left behind");
}

/// Where Windows puts crash reports. Elsewhere there is nothing to look at.
struct Reports {
    folders: Vec<PathBuf>,
    before: Vec<PathBuf>,
    control: PathBuf,
}

impl Reports {
    fn watch(folder: &Path) -> Self {
        let mut folders = Vec::new();
        if cfg!(windows) {
            // On a machine that is thrown away afterwards, ask Windows for complete copies of the
            // memory of anything that crashes. Someone's own PC is left as it is.
            if env::var_os("GITHUB_ACTIONS").is_some() {
                let key = r"HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps";
                let arguments = [
                    "add",
                    key,
                    "/v",
                    "DumpType",
                    "/t",
                    "REG_DWORD",
                    "/d",
                    "2",
                    "/f",
                ];
                let _ = Command::new("reg").args(arguments).status();
            }
            for (variable, rest) in [
                ("LOCALAPPDATA", r"Microsoft\Windows\WER"),
                ("ProgramData", r"Microsoft\Windows\WER"),
                ("LOCALAPPDATA", "CrashDumps"),
            ] {
                folders.push(Path::new(&env::var_os(variable).unwrap()).join(rest));
            }
        }
        let control = folder.join(format!("neofile-test-control{}", env::consts::EXE_SUFFIX));
        fs::copy(env::current_exe().unwrap(), &control).unwrap();
        let mut before = Vec::new();
        folders.iter().for_each(|folder| files(folder, &mut before));
        Self {
            folders,
            before,
            control,
        }
    }

    fn check(&self) {
        if !cfg!(windows) {
            return;
        }
        // Last, so that when their reports are there, those of the earlier crashes would be too.
        let controls = ["abort", "address"].map(|how| {
            let name = format!("neofile-control-{how}.exe");
            let copy = self.control.with_file_name(&name);
            fs::copy(&self.control, &copy).unwrap();
            let status = Command::new(&copy).args(["control", how]).status().unwrap();
            assert!(!status.success());
            name
        });
        let full = env::var_os("GITHUB_ACTIONS").is_some();
        let reported = |control: &String| {
            self.new_files()
                .iter()
                .any(|file| names(file, control) && (!full || holds(file, &mark("control"))))
        };
        let end = Instant::now() + Duration::from_secs(60);
        while !controls.iter().all(reported) && Instant::now() < end {
            thread::sleep(Duration::from_secs(1));
        }
        let proven = controls.iter().all(reported);
        assert!(
            proven || !full,
            "no report of the controls, so this proves nothing: {:?}",
            self.new_files()
        );
        for file in self.new_files() {
            for program in ["neofile-extract-pdf", "neofile-test-ocr"] {
                assert!(!names(&file, program), "{} was made", file.display());
                // Also when the report itself cannot be read.
                let folder = file.to_string_lossy().to_lowercase();
                assert!(!folder.contains(&program[..SHORTENED]), "{folder} was made");
            }
            for who in ["worker", "tesseract"] {
                assert!(!holds(&file, &mark(who)), "{} holds text", file.display());
            }
        }
        if !proven {
            println!("Windows made no report of the controls either: reports are off here");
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
