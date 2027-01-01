//! Tests with a fake llama-server, which needs no AI model.
//!
//! This program has its own `main` because copies of it play other programs. The name of the copy
//! says which. With `NEARFOLD_LLAMA_SERVER` and `NEARFOLD_TINY_MODEL` set to full paths, it also tests
//! the real llama-server with that model.

mod fake;
mod real;

use nearfold_model_runner::{
    Answer, Failure, Limits, MAX_TEXTS, Message, Programs, Purpose, Question, Role, Runner,
    TrustedModel,
};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs};
use tempfile::TempDir;

static GO: AtomicBool = AtomicBool::new(false);

fn main() {
    let this = env::current_exe().unwrap();
    let name = this.file_stem().unwrap().to_string_lossy().into_owned();
    if name.starts_with("llama-server") {
        fake::play(&name);
    } else if name == "app" {
        play_app();
    }
    let tests: &[(&str, fn())] = &[
        ("answers", answers),
        ("vectors", vectors),
        ("models that are not on the list", untrusted),
        ("programs that do not start", bad_programs),
        ("the lock-down", locked_down),
        ("the internet", outside),
        ("cancelling", cancelling),
        ("time limits", time_limits),
        ("the memory limit", memory_limit),
        ("a restart after a crash", restarts),
        ("stopping", stopping),
        ("the app is killed", app_killed),
        ("the real llama-server", real::test),
    ];
    let added = stray_exclusions();
    let only = env::args().nth(1).filter(|word| !word.starts_with('-'));
    let mut failed = 0;
    for (name, test) in tests {
        if only
            .as_ref()
            .is_some_and(|only| !name.contains(only.as_str()))
        {
            continue;
        }
        let started = Instant::now();
        let ok = std::panic::catch_unwind(test).is_ok();
        let result = if ok { "ok" } else { "FAILED" };
        println!("test {name} ... {result} ({:.1?})", started.elapsed());
        failed += i32::from(!ok);
    }
    remove_exclusions(&added);
    exit(failed.min(1));
}

/// Windows keeps this list for the user. Starting a runner adds the programs it starts to it, so
/// that no crash report is kept of them, and here those are copies made for a test.
const EXCLUSIONS: &str =
    r"HKCU\Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications";

/// The names the tests will put on the list that are not on it yet. One that the app put there
/// before stays.
fn stray_exclusions() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let mut names = vec![host().file_name().unwrap().to_string_lossy().into_owned()];
    names.extend(["llama-server.exe", "llama-server-old.exe", "text"].map(String::from));
    names.retain(|name| !reg(&["query", EXCLUSIONS, "/v", name]));
    names
}

fn remove_exclusions(names: &[String]) {
    for name in names {
        // One that no test reached is not there, and that is fine.
        reg(&["delete", EXCLUSIONS, "/v", name, "/f"]);
    }
}

fn reg(arguments: &[&str]) -> bool {
    Command::new("reg")
        .args(arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

struct Place {
    folder: TempDir,
}

impl Place {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("llama")).unwrap();
        fs::write(folder.path().join("secret.txt"), "secret").unwrap();
        Self { folder }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn text(&self, name: &str) -> String {
        self.path(name).to_str().unwrap().to_owned()
    }

    fn server(&self, name: &str) -> PathBuf {
        let path = self
            .path("llama")
            .join(format!("{name}{}", env::consts::EXE_SUFFIX));
        if !path.exists() {
            fs::copy(env::current_exe().unwrap(), &path).unwrap();
        }
        path
    }

    fn model(&self, mode: &str) -> PathBuf {
        let path = self.path(&format!("{mode}.gguf"));
        // A runner that has it open keeps others from writing on Windows.
        if !path.exists() {
            fs::write(&path, mode).unwrap();
        }
        path
    }

    fn runner(&self, mode: &str, limits: Limits) -> Runner {
        let programs = Programs {
            host: host(),
            server: self.server("llama-server"),
        };
        let model = self.model(mode);
        let trusted = trust(&model);
        Runner::new(programs, model, limits).with_test_models(trusted)
    }
}

fn host() -> PathBuf {
    env!("CARGO_BIN_EXE_nearfold-model-host").into()
}

fn trust(model: &Path) -> &'static [TrustedModel] {
    let bytes = fs::read(model).unwrap();
    let sha256: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Box::leak(Box::new([TrustedModel {
        name: "test",
        purpose: match model.file_stem().unwrap().to_str() {
            Some(name) if name.starts_with("search") => Purpose::Search,
            _ => Purpose::Answers,
        },
        size: bytes.len() as u64,
        sha256: sha256.leak(),
    }]))
}

fn quick() -> Limits {
    Limits {
        start: Duration::from_secs(30),
        answer: Duration::from_secs(30),
        silence: Duration::from_secs(10),
        memory_bytes: 1 << 30,
        ..Limits::default()
    }
}

fn question(text: &str) -> Question {
    Question {
        messages: vec![Message {
            role: Role::User,
            text: text.into(),
        }],
        max_tokens: 100,
        schema: None,
    }
}

fn ask(runner: &mut Runner, text: &str) -> Result<Answer, Failure> {
    runner.ask(&question(text), &GO, |_| {})
}

fn answers() {
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    assert!(!runner.is_running());
    runner.start(&GO).unwrap();
    assert!(runner.is_running());
    let mut pieces = Vec::new();
    let question = question("say नमस्ते \"you\"\n there");
    let answer = runner
        .ask(&question, &GO, |piece| pieces.push(piece.to_owned()))
        .unwrap();
    assert_eq!(answer.text, "नमस्ते \"you\"\n there");
    assert_eq!(pieces.concat(), answer.text);
    assert!(pieces.len() > 1);
    assert!(answer.complete);
    assert_eq!((answer.question_tokens, answer.answer_tokens), (7, 3));
    assert!(!ask(&mut runner, "cut short").unwrap().complete);
    // A refusal costs only itself.
    let process = ask(&mut runner, "pid").unwrap().text;
    assert_eq!(ask(&mut runner, "too-long"), Err(Failure::TooLong));
    assert_eq!(ask(&mut runner, "bad"), Err(Failure::Rejected));
    assert_eq!(ask(&mut runner, "pid").unwrap().text, process);
}

fn vectors() {
    let place = Place::new();
    let mut runner = place.runner("search", quick());
    let texts = |texts: &[&str]| {
        texts
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>()
    };
    // The other way round in the reply, so this also shows that each one gets its own.
    let two = runner.vectors(&texts(&["ab", "abcd"]), &GO).unwrap();
    assert_eq!(two, [[2.0, 1.0], [4.0, 1.0]]);
    assert_eq!(runner.vectors(&[], &GO), Ok(Vec::new()));
    // A refusal costs only itself.
    let process = runner.vectors(&texts(&["pid"]), &GO).unwrap();
    for word in ["too-long", "far-too-long"] {
        assert_eq!(runner.vectors(&texts(&[word]), &GO), Err(Failure::TooLong));
    }
    assert_eq!(runner.vectors(&texts(&["pid"]), &GO).unwrap(), process);
    let many = vec!["a".to_owned(); MAX_TEXTS + 1];
    assert_eq!(runner.vectors(&many, &GO), Err(Failure::Rejected));
    // This model writes no answers, and the other one makes no vectors.
    assert_eq!(ask(&mut runner, "say x"), Err(Failure::Rejected));
    assert_eq!(runner.vectors(&texts(&["pid"]), &GO).unwrap(), process);
    let mut other = place.runner("good", quick());
    assert_eq!(other.vectors(&texts(&["a"]), &GO), Err(Failure::Rejected));
    // What cannot be calculated with is never handed on, and a new process takes over.
    for word in ["none", "zeros", "uneven", "text", "crash"] {
        let result = runner.vectors(&texts(&["ab", word]), &GO);
        assert_eq!(result, Err(Failure::Crashed), "{word}");
        assert_eq!(runner.vectors(&texts(&["ab"]), &GO).unwrap(), [[2.0, 1.0]]);
    }
    let started = Instant::now();
    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
        });
        let result = runner.vectors(&texts(&["wait"]), &cancel);
        assert_eq!(result, Err(Failure::Cancelled));
    });
    assert!(started.elapsed() < Duration::from_secs(8));
    assert_eq!(runner.vectors(&texts(&["ab"]), &GO).unwrap(), [[2.0, 1.0]]);
}

fn untrusted() {
    let place = Place::new();
    let programs = Programs {
        host: host(),
        server: place.server("llama-server"),
    };
    // With the shipped list, as in the app.
    let mut runner = Runner::new(programs.clone(), place.model("good"), quick());
    assert_eq!(runner.start(&GO), Err(Failure::NotTrusted));
    assert_eq!(ask(&mut runner, "say x"), Err(Failure::NotTrusted));
    let mut runner = Runner::new(programs, place.path("none"), quick());
    assert_eq!(runner.start(&GO), Err(Failure::ModelUnreadable));
    // A file that changes after the check, between two starts.
    let mut runner = place.runner("good", quick());
    runner.start(&GO).unwrap();
    let changed = fs::write(place.path("good.gguf"), "evil");
    if cfg!(windows) {
        assert!(changed.is_err());
    } else {
        changed.unwrap();
        ask(&mut runner, "crash").unwrap_err();
        assert_eq!(ask(&mut runner, "say x"), Err(Failure::NotTrusted));
    }
}

fn bad_programs() {
    let place = Place::new();
    let start = |host: PathBuf, server: PathBuf| {
        let model = place.model("good");
        let trusted = trust(&model);
        Runner::new(Programs { host, server }, model, quick())
            .with_test_models(trusted)
            .start(&GO)
    };
    let good = place.server("llama-server");
    assert_eq!(
        start(host(), place.server("llama-server-old")),
        Err(Failure::ProgramTooOld)
    );
    assert_eq!(
        start(host(), place.path("llama").join("none")),
        Err(Failure::NotAvailable)
    );
    assert_eq!(
        start(host(), "llama-server".into()),
        Err(Failure::NotAvailable)
    );
    assert_eq!(
        start(place.path("none"), good.clone()),
        Err(Failure::NotAvailable)
    );
    let not_a_program = place.path("llama").join("text");
    fs::write(&not_a_program, "x").unwrap();
    assert_eq!(start(host(), not_a_program), Err(Failure::NotAvailable));

    let mut runner = place.runner("crash", quick());
    assert_eq!(runner.start(&GO), Err(Failure::ModelNotLoaded));
    // One that takes questions from anybody.
    let mut runner = place.runner("open", quick());
    assert_eq!(runner.start(&GO), Err(Failure::NotConfined));
    let limits = Limits {
        start: Duration::from_secs(2),
        ..quick()
    };
    let mut runner = place.runner("slow", limits);
    assert_eq!(runner.start(&GO), Err(Failure::TimedOut));
    assert!(!runner.is_running());
}

fn locked_down() {
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = listener.local_addr().unwrap().to_string();
    let shell = if cfg!(windows) {
        r"C:\Windows\System32\cmd.exe"
    } else {
        "/bin/sh"
    };
    let secret = place.text("secret.txt");
    let new = place.text("new.txt");
    let folder = place.text("");
    let inside = place.text("llama/new.txt");
    let model = place.text("good.gguf");
    let home = env::home_dir().unwrap().to_str().unwrap().to_owned();
    #[allow(unused_mut)]
    let mut attempts = vec![
        ("read", secret.as_str()),
        ("write", &secret),
        ("delete", &secret),
        ("write", &new),
        ("write", &inside),
        ("write", &model),
        ("list", &folder),
        ("list", &home),
        ("tcp", &local),
        // Addresses that belong to nobody. Only a system that refuses to try says "denied".
        ("tcp", "192.0.2.1:443"),
        ("tcp", "[2001:db8::1]:443"),
        ("run", shell),
    ];
    let this = std::process::id().to_string();
    #[cfg(target_os = "linux")]
    let unix = place.text("other.sock");
    #[cfg(target_os = "linux")]
    let _other = {
        attempts.extend([
            ("unix", unix.as_str()),
            // Windows says "done" and drops it, so there `outside` has to show it.
            ("udp", "192.0.2.1:53"),
            ("listen", "127.0.0.1:0"),
            ("kill", &this),
            ("mode", &secret),
        ]);
        std::os::unix::net::UnixListener::bind(&unix).unwrap()
    };
    let _ = this;
    let mut open = Vec::new();
    for (what, with) in attempts {
        let result = ask(&mut runner, &format!("{what} {with}")).unwrap().text;
        println!("     {what:6} {result}");
        // Windows drops a connection to this PC without a word, and the job refuses another program
        // with its own error.
        let refused = match what {
            _ if result == "denied" => true,
            "tcp" if with == local => cfg!(windows) && result == "TimedOut",
            // Without IPv6 on this PC, Windows says so before it looks at any right.
            "tcp" => cfg!(windows) && result == "NetworkUnreachable",
            "run" => cfg!(windows) && result != "done",
            _ => false,
        };
        if !refused {
            open.push(format!("{what} {with}: {result}"));
        }
    }
    assert!(open.is_empty(), "not refused: {open:#?}");
    assert_eq!(fs::read_to_string(&secret).unwrap(), "secret");
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
    // The same attempts work without the lock-down, so the results above mean something.
    for (what, with) in [("read", &secret), ("list", &folder), ("tcp", &local)] {
        assert_eq!(fake::attempt(what, with), "done", "{what}");
    }
}

/// Uses the internet, so it runs only if `NEARFOLD_NAME_SERVER` is set to the address and port of a name
/// server that this PC can reach.
fn outside() {
    let Ok(server) = env::var("NEARFOLD_NAME_SERVER") else {
        println!("     skipped: NEARFOLD_NAME_SERVER is not set");
        return;
    };
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    let mut open = Vec::new();
    for (what, with) in [
        ("dns", server.as_str()),
        ("lookup", "example.com"),
        ("tcp", &server),
    ] {
        let free = fake::attempt(what, with);
        let locked = ask(&mut runner, &format!("{what} {with}")).unwrap().text;
        println!("     {what:6} {locked} (without the lock-down: {free})");
        if locked == "done" {
            open.push(what);
        }
        assert_eq!(free, "done", "{what} must work without the lock-down");
    }
    assert!(open.is_empty(), "not refused: {open:?}");
}

fn cancelling() {
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    let process = ask(&mut runner, "pid").unwrap().text;
    let after_text = |runner: &mut Runner, text: &str| {
        let cancel = AtomicBool::new(false);
        let mut asked = None;
        let result = runner.ask(&question(text), &cancel, |_| {
            asked.get_or_insert_with(Instant::now);
            cancel.store(true, Ordering::Relaxed);
        });
        (result, asked.unwrap().elapsed())
    };
    let (result, time) = after_text(&mut runner, "endless");
    assert_eq!(result, Err(Failure::Cancelled));
    assert!(time < Duration::from_secs(2), "{time:?}");
    // It stopped working, and the same process answers the next question.
    assert_eq!(ask(&mut runner, "pid").unwrap().text, process);
    // One that does not stop is ended.
    let (result, time) = after_text(&mut runner, "deaf");
    assert_eq!(result, Err(Failure::Cancelled));
    assert!(time < Duration::from_secs(8), "{time:?}");
    wait_for_end(&process);
    assert_ne!(ask(&mut runner, "pid").unwrap().text, process);
    // While the model is being opened, and before anything starts.
    let mut runner = place.runner("slow", quick());
    let cancel = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(500));
            cancel.store(true, Ordering::Relaxed);
        });
        assert_eq!(runner.start(&cancel), Err(Failure::Cancelled));
    });
    assert_eq!(
        runner.ask(&question("say x"), &cancel, |_| {}),
        Err(Failure::Cancelled)
    );
}

fn time_limits() {
    let place = Place::new();
    let limits = Limits {
        answer: Duration::from_secs(1),
        ..quick()
    };
    let mut runner = place.runner("good", limits);
    let process = ask(&mut runner, "pid").unwrap().text;
    assert_eq!(ask(&mut runner, "endless"), Err(Failure::TimedOut));
    assert_eq!(ask(&mut runner, "pid").unwrap().text, process);
    let limits = Limits {
        silence: Duration::from_secs(1),
        ..quick()
    };
    let mut runner = place.runner("good", limits);
    let process = ask(&mut runner, "pid").unwrap().text;
    assert_eq!(ask(&mut runner, "stall"), Err(Failure::Stalled));
    wait_for_end(&process);
    assert_eq!(ask(&mut runner, "say x").unwrap().text, "x");
}

fn memory_limit() {
    let place = Place::new();
    let limits = Limits {
        memory_bytes: 300 << 20,
        ..quick()
    };
    let mut runner = place.runner("good", limits);
    assert_eq!(ask(&mut runner, "memory 100").unwrap().text, "took 100");
    assert_eq!(ask(&mut runner, "memory 400"), Err(Failure::Crashed));
    assert_eq!(ask(&mut runner, "say x").unwrap().text, "x");
}

fn restarts() {
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    for how in ["crash", "abort", "garbage", "flood"] {
        let mut text = String::new();
        let result = runner.ask(&question(how), &GO, |piece| text += piece);
        assert_eq!(result, Err(Failure::Crashed), "{how}");
        assert_eq!(ask(&mut runner, "say x").unwrap().text, "x", "{how}");
    }
    // One that ended between two questions costs nothing.
    let process = ask(&mut runner, "pid").unwrap().text;
    kill(&process);
    wait_for_end(&process);
    assert_eq!(ask(&mut runner, "say x").unwrap().text, "x");
}

fn stopping() {
    let place = Place::new();
    let mut runner = place.runner("good", quick());
    let process = ask(&mut runner, "pid").unwrap().text;
    runner.stop();
    wait_for_end(&process);
    // The model file is free again.
    fs::remove_file(place.path("good.gguf")).unwrap();
    let mut runner = place.runner("good", quick());
    let process = ask(&mut runner, "pid").unwrap().text;
    drop(runner);
    wait_for_end(&process);
}

/// Tells which process answers, then waits to be killed. Its folder is the one of the test.
fn play_app() -> ! {
    let folder = env::args().nth(1).unwrap();
    let model = Path::new(&folder).join("good.gguf");
    let programs = Programs {
        host: host(),
        server: Path::new(&folder)
            .join("llama")
            .join(format!("llama-server{}", env::consts::EXE_SUFFIX)),
    };
    let trusted = trust(&model);
    let mut runner = Runner::new(programs, model, quick()).with_test_models(trusted);
    println!("{}", ask(&mut runner, "pid").unwrap().text);
    let _ = ask(&mut runner, "endless");
    exit(1);
}

fn app_killed() {
    let place = Place::new();
    place.server("llama-server");
    place.model("good");
    let app = place.path(&format!("app{}", env::consts::EXE_SUFFIX));
    fs::copy(env::current_exe().unwrap(), &app).unwrap();
    let mut app = Command::new(app)
        .arg(place.path(""))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut process = String::new();
    BufReader::new(app.stdout.take().unwrap())
        .read_line(&mut process)
        .unwrap();
    let process = process.trim();
    assert!(is_alive(process));
    app.kill().unwrap();
    app.wait().unwrap();
    wait_for_end(process);
}

fn wait_for_end(process: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    while is_alive(process) {
        assert!(Instant::now() < end, "still running");
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn is_alive(process: &str) -> bool {
    // One that has ended but was not collected yet counts as ended.
    fs::read_to_string(format!("/proc/{process}/stat"))
        .is_ok_and(|stat| !stat.rsplit(')').next().unwrap().starts_with(" Z"))
}

#[cfg(windows)]
fn is_alive(process: &str) -> bool {
    let output = Command::new("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {process}")])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{process}\""))
}

fn kill(process: &str) {
    let status = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/F", "/PID", process])
            .status()
    } else {
        Command::new("kill").args(["-9", process]).status()
    };
    assert!(status.unwrap().success());
}
