mod common;

use common::*;
use nearfold_core::{Engine, ErrorCode, ExclusionKind, JobState, SystemFolders};
use std::fs;
use std::path::Path;

const SECRET: &str = "marker-7f3a-inside-the-file";

/// Every byte Nearfold has written: index, log and anything else in its folder.
fn stored(data: &Path) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut waiting = vec![data.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path);
            } else if path.file_name().unwrap() != "index.lock" {
                bytes.extend(fs::read(path).unwrap());
            }
        }
    }
    bytes
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|part| part == text.as_bytes())
}

#[test]
fn contents_are_never_stored_and_paths_stay_out_of_the_log() {
    let setup = Setup::new();
    setup.write("diary/thoughts.txt", SECRET);
    link_folder(
        &setup.files.join("diary").join("shortcut"),
        setup.temp.path(),
    );
    let root = setup.add();
    setup.scan(&root);
    setup.find("private search words");
    let data = setup.temp.path().join("data");
    let log = || fs::read_to_string(data.join("logs/nearfold.log")).unwrap();

    let hidden = log();
    assert!(hidden.contains("skipped link_skipped <hidden>"), "{hidden}");
    for private in ["diary", "thoughts", "shortcut", "private search"] {
        assert!(!hidden.contains(private), "the log contains {private}");
    }

    // Even with folder names allowed, contents and searches stay out.
    setup
        .engine
        .with(|index| index.set_setting("privacy.redactLogs", "off"))
        .unwrap();
    setup.scan(&root);
    let shown = log();
    assert!(shown.contains("diary/shortcut"));
    assert!(!shown.contains(SECRET) && !shown.contains("private search"));
    assert!(!holds(&stored(&data), SECRET));
}

#[test]
fn reset_removes_the_index_and_leaves_originals_alone() {
    let setup = Setup::with_corpus(300);
    let before = snapshot(&setup.files);
    let root = setup.add();
    setup.scan(&root);
    let status = setup
        .engine
        .with(|index| Ok(index.privacy_status()))
        .unwrap();
    assert!(status.index_bytes > 50_000 && !status.encrypted);
    assert!(Path::new(&status.index_path).exists() && Path::new(&status.log_path).exists());

    let refused = setup.engine.reset_index(false).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    assert_eq!(setup.find("").len(), 300);

    // Also while a scan is running.
    setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup.engine.reset_index(true).unwrap();
    assert!(setup.find("").is_empty());
    assert!(
        setup
            .engine
            .with(|index| index.list_roots())
            .unwrap()
            .is_empty()
    );
    assert!(!holds(&stored(&setup.temp.path().join("data")), "invoice"));
    assert!(snapshot(&setup.files) == before);

    // And it works again afterwards.
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(setup.find("").len(), 300);
}

#[test]
fn a_damaged_index_is_reported_and_can_be_replaced() {
    let temp = tempfile::tempdir().unwrap();
    drop(open(temp.path()));
    fs::write(temp.path().join("data/index.db"), vec![1_u8; 10_000]).unwrap();
    let engine = open(temp.path());
    let error = engine.with(|index| index.list_roots()).unwrap_err();
    assert_eq!(error.code, ErrorCode::IndexDamaged);
    engine.reset_index(true).unwrap();
    assert!(engine.with(|index| index.list_roots()).unwrap().is_empty());
}

#[test]
fn a_second_copy_of_the_app_is_refused() {
    let setup = Setup::new();
    let second = Engine::open(&setup.temp.path().join("data"), SystemFolders::default());
    assert_eq!(second.err().unwrap().code, ErrorCode::AlreadyRunning);
}

#[test]
fn default_and_custom_skip_rules_are_followed() {
    let temp = tempfile::tempdir().unwrap();
    let files = temp.path().join("files");
    let write = |name: &str| {
        let path = files.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    };
    for name in [
        "keep.txt",
        "Windows/system.dll",
        "$Recycle.Bin/deleted.txt",
        "lost+found/found.txt",
        "app/node_modules/library.js",
        "download.crdownload",
        "Old/skipped by name.txt",
        "exact/skipped by path.txt",
        "disc.iso",
    ] {
        write(name);
    }
    let system = SystemFolders(vec![fs::canonicalize(files.join("Windows")).unwrap()]);
    // Nearfold's own folder lies inside the scanned one, and must not index itself.
    let engine = Engine::open(&files.join("nearfold data"), system).unwrap();
    let setup = Setup {
        temp,
        engine,
        files,
    };
    let root = setup.add();
    setup
        .engine
        .with(|index| {
            index.add_exclusion(None, ExclusionKind::DirName, "Old")?;
            index.add_exclusion(None, ExclusionKind::Extension, ".ISO")?;
            let path = display(&setup.files.join("exact"));
            index.add_exclusion(Some(root.id), ExclusionKind::Path, &path)
        })
        .unwrap();
    setup.scan(&root);
    let mut expected = vec!["keep.txt"];
    // Each system has its own reserved folder names.
    expected.push(if cfg!(windows) {
        "found.txt"
    } else {
        "deleted.txt"
    });
    expected.sort_unstable();
    assert_eq!(setup.names(""), expected);

    // Removing a rule brings the files back at the next scan.
    let rules = setup.engine.with(|index| index.list_exclusions()).unwrap();
    let old = rules.iter().find(|rule| rule.pattern == "Old").unwrap();
    setup
        .engine
        .with(|index| index.remove_exclusion(old.id))
        .unwrap();
    setup
        .engine
        .with(|index| index.set_setting("scan.skipSystem", "off"))
        .unwrap();
    setup.scan(&root);
    assert_eq!(setup.names("by name").len(), 1);
    assert_eq!(setup.names("system").len(), 1);
}

#[test]
fn hidden_files_are_skipped_until_asked_for() {
    let setup = Setup::new();
    // Linux hides by name, Windows by a mark on the file.
    let name = if cfg!(windows) {
        "hidden.txt"
    } else {
        ".hidden.txt"
    };
    let path = setup.write(name, "x");
    if cfg!(windows) {
        let result = std::process::Command::new("attrib")
            .arg("+h")
            .arg(&path)
            .status()
            .unwrap();
        assert!(result.success());
    }
    let root = setup.add();
    setup.scan(&root);
    assert!(setup.names("").is_empty());
    setup
        .engine
        .with(|index| index.set_setting("scan.skipHidden", "off"))
        .unwrap();
    setup.scan(&root);
    assert_eq!(setup.names(""), [name]);
}

#[test]
fn settings_start_safe_and_unknown_ones_are_refused() {
    let setup = Setup::new();
    let settings = setup.engine.with(|index| index.get_settings()).unwrap();
    assert_eq!(
        Vec::from_iter(settings),
        [
            ("privacy.redactLogs", "on"),
            ("scan.skipHidden", "on"),
            ("scan.skipSystem", "on")
        ]
    );
    let after = setup
        .engine
        .with(|index| index.set_setting("scan.skipHidden", "off"))
        .unwrap();
    assert_eq!(after["scan.skipHidden"], "off");
    for (key, value) in [
        ("network.on", "on"),
        ("index.ready", "off"),
        ("scan.skipHidden", "maybe"),
    ] {
        let error = setup
            .engine
            .with(|index| index.set_setting(key, value))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}
