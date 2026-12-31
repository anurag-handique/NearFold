//! An import whose program is killed in the middle of it, which no clean-up code survives.

mod common;

use common::{Desk, Gguf, import, names};
use nearfold_model_store::{Error, Phase, Store};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

const STORE: &str = "NEARFOLD_TEST_STORE";
const FILE: &str = "NEARFOLD_TEST_FILE";
const PHASE: &str = "NEARFOLD_TEST_PHASE";
const READY: &str = "half-way";

/// Does nothing in an ordinary run. The test below starts it as a separate program.
#[test]
fn child() {
    let Some(store) = std::env::var_os(STORE) else {
        return;
    };
    let phase = match std::env::var(PHASE).unwrap().as_str() {
        "copying" => Phase::Copying,
        _ => Phase::Checking,
    };
    let store = Store::open(&PathBuf::from(store)).unwrap();
    let preview = store
        .examine(&PathBuf::from(std::env::var_os(FILE).unwrap()))
        .unwrap();
    let _ = store.import(&preview, None, &|| false, &mut |step| {
        if step.phase == phase {
            // Not `println`, which the test runner would keep to itself.
            writeln!(std::io::stdout(), "\n{READY}").unwrap();
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[test]
fn a_killed_import_leaves_no_model_and_is_cleaned_up() {
    for phase in ["copying", "checking"] {
        let desk = Desk::new();
        let bytes = Gguf::licensed().bytes();
        let original = desk.file("a.gguf", &bytes);
        let store = desk.store();

        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--nocapture"])
            .env(STORE, desk.store_path())
            .env(FILE, &original)
            .env(PHASE, phase)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let ready = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .any(|line| line.unwrap() == READY);
        assert!(ready);

        let incoming = desk.store_path().join("incoming");
        assert_eq!(names(&incoming).len(), 1);
        let preview = store.examine(&original).unwrap();
        assert_eq!(import(&store, &preview, None), Err(Error::Busy));
        child.kill().unwrap();
        child.wait().unwrap();

        // The part that was copied is on the disk, but it was never a model.
        assert_eq!(names(&incoming).len(), 1);
        assert_eq!(store.list().unwrap(), Default::default());
        desk.assert_tidy(0);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        import(&store, &preview, None).unwrap();
        desk.assert_tidy(1);
    }
}
