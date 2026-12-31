//! Workers that misbehave, whole chains of programs that must end, and crash reports.
//!
//! This program has its own `main` because copies of it play other programs. The name of the copy
//! says which.

#[path = "../common/mod.rs"]
mod common;
mod inherited;
mod reports;

use common::*;
use nearfold_extract_worker::Extractor;
use nearfold_extract_worker::platform::Input;
use nearfold_extract_worker::protocol::{
    Failure, Item, Kind, Limits, Part, PdfLimits, Place, Reply, Request, Summary, read_line,
    write_line,
};
use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio, exit};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, hint};

fn main() {
    let this = env::current_exe().unwrap();
    let name = this.file_stem().unwrap().to_string_lossy().into_owned();
    if let Some(how) = name.strip_prefix("nearfold-fake-") {
        play_worker(how);
    } else if name == "nearfold-test-ocr" {
        play_tesseract();
    } else if name == "nearfold-test-app" {
        play_app(this.parent().unwrap());
    } else if name.starts_with("nearfold-control") {
        reports::play_control();
    } else if env::args().nth(1).as_deref() == Some("run") {
        run_tests();
    } else {
        start_afresh();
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
    exit(if status.success() { 0 } else { 1 });
}

fn run_tests() {
    // The first builds the PDF reader, which the others need.
    worker();
    let tests: [(&str, fn()); 8] = [
        ("one file, for reading only", one_file_only),
        ("broken workers", broken_workers),
        ("a stuck chain, cancelled", || {
            stuck_chain(Stopped::Cancelled)
        }),
        ("a stuck chain, out of time", || stuck_chain(Stopped::Late)),
        ("a stuck chain, worker killed", || {
            stuck_chain(Stopped::WorkerKilled)
        }),
        ("a stuck chain, app killed", app_killed),
        (
            "a stuck chain, app killed while tidying up",
            app_killed_while_tidying_up,
        ),
        ("everything killed at once", everything_killed),
    ];
    let failed = thread::scope(|scope| {
        let running = tests.map(|(name, test)| (name, scope.spawn(test)));
        running.into_iter().fold(false, |failed, (name, test)| {
            let ok = test.join().is_ok();
            println!("{name}: {}", if ok { "ok" } else { "FAILED" });
            failed | !ok
        })
    });
    assert!(!failed);
    // Alone, because it looks at every report that appears meanwhile.
    reports::run();
    println!("crash reports: ok");
}

fn own_copy(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(program(name));
    place(&env::current_exe().unwrap(), &path);
    path
}

// Workers that misbehave, as if a document had taken them over.

fn say(reply: &Reply) {
    let mut line = Vec::new();
    write_line(&mut line, reply).unwrap();
    // The app has had enough of it.
    if io::stdout().write_all(&line).is_err() || io::stdout().flush().is_err() {
        exit(0);
    }
}

fn piece(text: &str) -> Item {
    Item::Text(Part {
        place: Place::Row { row: 1 },
        text: text.to_owned(),
    })
}

fn play_worker(how: &str) {
    let mut input = BufReader::new(Input::new());
    let closed = how == "inspects" && inherited::present_then_closed();
    let _: Option<Request> = read_line(&mut input, 1 << 20);
    if how == "refuses" {
        say(&Reply::Refused);
        return;
    }
    say(&Reply::Ready);
    let Some(Request::Extract { id, file, .. }) = read_line(&mut input, 1 << 20) else {
        return;
    };
    if how == "early-end" {
        return;
    }
    say(&Reply::Started { id });
    let done = Reply::Done {
        id,
        summary: Summary::default(),
    };
    let items = |id, items| Reply::Items { id, items };
    match how {
        // Says "ok" if it has the one file, cannot change it and has lost the other one.
        "inspects" => {
            let mut file = input.get_mut().take_file(file).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            let writable = file.write_all(b"changed").is_ok() || file.set_len(0).is_ok();
            let good = closed && text == "one file" && !writable;
            say(&items(id, vec![piece(if good { "ok" } else { "not ok" })]));
            say(&done);
        }
        "ends" => say(&items(id, vec![piece("a")])),
        "garbage" => println!("this is not a message"),
        "wrong-id" => say(&items(id + 1, vec![piece("a")])),
        "starts-twice" => {
            say(&Reply::Started { id });
            say(&done);
        }
        "too-much-text" => {
            say(&items(id, vec![piece(&"a".repeat(5001))]));
            say(&done);
        }
        "endless-line" => loop {
            let _ = io::stdout().write_all(&[b' '; 4096]).map_err(|_| exit(0));
        },
        "endless-empty-items" => loop {
            say(&items(id, vec![piece(""); 1000]));
        },
        "endless-nothing" => loop {
            say(&items(id, Vec::new()));
        },
        // Ignores being asked to stop, and its input closing.
        "hangs" => loop {
            thread::sleep(Duration::from_secs(1));
        },
        _ => unreachable!(),
    }
}

fn one_file_only() {
    let folder = folder();
    let program = own_copy(folder.path(), "nearfold-fake-inspects");
    let path = folder.path().join("document");
    fs::write(&path, "one file").unwrap();
    // The app should open it for reading only. This makes sure that it does not matter.
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let other = file_that_is_inherited(folder.path());
    let mut extractor = Extractor::new(program, Limits::default(), None);
    let (result, items) = read(&mut extractor, &file, Kind::Text);
    assert!(result.is_ok());
    assert_eq!(text(&items), "ok");
    assert_eq!(fs::read(&path).unwrap(), b"one file");
    drop(other);
}

/// As a careless library in the app might open one. Its number is left where the worker finds it.
fn file_that_is_inherited(folder: &Path) -> fs::File {
    let other = folder.join("other");
    fs::write(&other, "another file").unwrap();
    let other = fs::File::open(other).unwrap();
    let number = inherited::allow(&other);
    fs::write(folder.join("number"), number.to_string()).unwrap();
    other
}

fn broken_workers() {
    let folder = folder();
    let limits = Limits {
        time: Duration::from_millis(100),
        output_bytes: 5000,
        pdf: PdfLimits {
            page_text_bytes: 5000,
            ..PdfLimits::default()
        },
        ..Limits::default()
    };
    let check = |how: &str, expected: Failure| {
        let program = own_copy(folder.path(), &format!("nearfold-fake-{how}"));
        let mut extractor = Extractor::new(program, limits, None);
        let started = Instant::now();
        let (result, items) = read(&mut extractor, &file(b"x"), Kind::Text);
        assert_eq!(result, Err(expected), "{how}");
        assert_eq!(extractor.process_id(), None, "{how}");
        assert!(text_bytes(&items) <= 5000, "{how}");
        assert!(started.elapsed() < Duration::from_secs(20), "{how}");
    };
    thread::scope(|scope| {
        let cases = [
            ("refuses", Failure::NotAvailable),
            ("early-end", Failure::NotAvailable),
            ("ends", Failure::Crashed),
            ("garbage", Failure::Crashed),
            ("wrong-id", Failure::Crashed),
            ("starts-twice", Failure::Crashed),
            ("too-much-text", Failure::Crashed),
            ("endless-line", Failure::Crashed),
            ("endless-empty-items", Failure::Crashed),
            ("endless-nothing", Failure::TimedOut),
            ("hangs", Failure::TimedOut),
        ];
        for (how, expected) in cases {
            scope.spawn(move || check(how, expected));
        }
    });
}

// The whole chain, stuck at its far end: app, worker, PDF reader, Tesseract.

/// Told what to do by a file in the language data folder.
fn play_tesseract() {
    let mut picture = Vec::new();
    io::stdin().read_to_end(&mut picture).unwrap();
    let data = env::args()
        .skip_while(|word| word != "--tessdata-dir")
        .nth(1);
    let data = PathBuf::from(data.unwrap());
    let how = fs::read_to_string(data.join("how")).unwrap();
    fs::write("left-behind.txt", "a picture of the page").unwrap();
    if how != "stuck" {
        reports::crash("tesseract", &how);
    }
    // Shows that it is still alive.
    for count in 0..=u32::MAX {
        fs::write(data.join("alive"), count.to_string()).unwrap();
        hint::black_box(&picture);
        thread::sleep(Duration::from_millis(20));
    }
}

fn prepare(folder: &Path) -> PathBuf {
    fs::write(folder.join("how"), "stuck").unwrap();
    own_copy(folder, "nearfold-test-ocr");
    install(folder)
}

fn chain(folder: &Path, limits: Limits) -> Extractor {
    let program = folder.join(program("nearfold-extract-worker"));
    let ocr = ocr(folder.join(common::program("nearfold-test-ocr")), folder);
    Extractor::new(program, limits, Some(ocr))
}

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < end, "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn is_running(folder: &Path) -> bool {
    folder.join("alive").exists()
}

/// Only its lock file, which is empty, may stay until the next document.
fn temporary_folder(folder: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(folder.join("temporary")).unwrap();
    entries
        .map(|entry| entry.unwrap().path())
        .find(|path| path.is_dir())
}

/// Stops the temporary folder from being deleted until a moment after `meanwhile`, as a virus scanner
/// can.
fn in_use(temporary: &Path, meanwhile: impl FnOnce()) {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(temporary.join("left-behind.txt"))
            .unwrap()
    };
    // Makes no difference to an administrator.
    #[cfg(unix)]
    let set = |mode| {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(temporary, fs::Permissions::from_mode(mode))
    };
    #[cfg(unix)]
    set(0o500).unwrap();
    meanwhile();
    thread::sleep(Duration::from_millis(1500));
    #[cfg(windows)]
    drop(file);
    // Already deleted for an administrator.
    #[cfg(unix)]
    let _ = set(0o700);
}

fn all_ended(folder: &Path) {
    // The PDF reader deletes its folder as the last thing it does.
    wait_for("temporary files were left behind", || {
        temporary_folder(folder).is_none()
    });
    let before = fs::read(folder.join("alive")).unwrap();
    thread::sleep(Duration::from_millis(500));
    let after = fs::read(folder.join("alive")).unwrap();
    assert_eq!(before, after, "Tesseract is still running");
}

#[derive(Clone, Copy, PartialEq)]
enum Stopped {
    Cancelled,
    Late,
    WorkerKilled,
}

fn stuck_chain(how: Stopped) {
    let folder = folder();
    let folder = folder.path();
    prepare(folder);
    let mut limits = Limits::default();
    if how == Stopped::Late {
        // Long enough for a slow machine to reach Tesseract first.
        limits.pdf.total_time = Duration::from_secs(20);
    }
    let mut extractor = chain(folder, limits);
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id().unwrap();
    let cancel = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        scope.spawn(|| {
            wait_for("Tesseract was not started", || is_running(folder));
            match how {
                Stopped::Cancelled => cancel.store(true, Ordering::Relaxed),
                Stopped::Late => {}
                Stopped::WorkerKilled => {
                    in_use(&temporary_folder(folder).unwrap(), || kill(process));
                }
            }
        });
        extractor.extract(&fixture("scan.pdf"), Kind::Pdf, &cancel, |_| {})
    });
    let (expected, survives) = match how {
        Stopped::Cancelled => (Failure::Cancelled, true),
        Stopped::Late => (Failure::TimedOut, true),
        Stopped::WorkerKilled => (Failure::Crashed, false),
    };
    assert_eq!(result, Err(expected));
    assert_eq!(extractor.process_id(), survives.then_some(process));
    all_ended(folder);
    // And the next document is read.
    let (result, items) = read(&mut extractor, &file(b"next"), Kind::Text);
    assert_eq!((result.is_ok(), text(&items).as_str()), (true, "next"));
    // A PDF also clears away the lock file of the one that was killed.
    read(&mut extractor, &fixture("text.pdf"), Kind::Pdf)
        .0
        .unwrap();
    let left = fs::read_dir(folder.join("temporary")).unwrap();
    assert_eq!(left.count(), 0);
}

/// Cancels the document when a file says so.
fn play_app(folder: &Path) {
    let mut extractor = chain(folder, Limits::default());
    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            while !folder.join("cancel").exists() {
                thread::sleep(Duration::from_millis(10));
            }
            cancel.store(true, Ordering::Relaxed);
        });
        let _ = extractor.extract(&fixture("scan.pdf"), Kind::Pdf, &cancel, |_| {});
    });
}

fn start_app(folder: &Path) -> Child {
    prepare(folder);
    let app = own_copy(folder, "nearfold-test-app");
    let app = Command::new(app).stdout(Stdio::null()).spawn().unwrap();
    wait_for("Tesseract was not started", || is_running(folder));
    app
}

fn app_killed() {
    let folder = folder();
    let folder = folder.path();
    let mut app = start_app(folder);
    app.kill().unwrap();
    app.wait().unwrap();
    all_ended(folder);
}

/// By then the PDF reader is gone, so only the worker can still delete the files.
fn app_killed_while_tidying_up() {
    let folder = folder();
    let folder = folder.path();
    let mut app = start_app(folder);
    in_use(&temporary_folder(folder).unwrap(), || {
        fs::write(folder.join("cancel"), "").unwrap();
        // The worker gives the PDF reader two seconds.
        thread::sleep(Duration::from_millis(2500));
        app.kill().unwrap();
        app.wait().unwrap();
    });
    all_ended(folder);
}

/// As when the computer loses power. Nothing can tidy up then, so the next document has to, and not
/// only the next PDF.
fn everything_killed() {
    let folder = folder();
    let folder = folder.path();
    install(folder);
    let left = folder.join("temporary").join("ocr-1-0");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("left-behind.txt"), "a picture of the page").unwrap();
    fs::write(left.with_extension("lock"), "").unwrap();
    let mut extractor = chain(folder, Limits::default());
    read(&mut extractor, &file(b"next"), Kind::Text).0.unwrap();
    wait_for("temporary files were left behind", || {
        fs::read_dir(folder.join("temporary")).unwrap().count() == 0
    });
}
