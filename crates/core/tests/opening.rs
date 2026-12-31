//! Opening and showing files. Nothing is ever started here: the launcher only takes notes.

mod common;

use common::*;
use nearfold_core::{Engine, ErrorCode, Launcher, Root};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Default)]
struct Notes(RefCell<Vec<String>>);

impl Notes {
    fn take(&self) -> Vec<String> {
        self.0.take()
    }
}

impl Launcher for Notes {
    fn open(&self, path: &Path) -> io::Result<()> {
        self.0.borrow_mut().push(format!("open {}", path.display()));
        Ok(())
    }

    fn reveal(&self, path: &Path) -> io::Result<()> {
        self.0.borrow_mut().push(format!("show {}", path.display()));
        Ok(())
    }
}

/// Neither works, both for the same reason, and the system is not asked for anything.
fn refused(engine: &Engine, id: i64) -> ErrorCode {
    let notes = Notes::default();
    let open = engine.open_file(id, &notes).unwrap_err();
    let reveal = engine.reveal_file(id, &notes).unwrap_err();
    assert_eq!(open.code, reveal.code);
    assert!(notes.take().is_empty());
    open.code
}

fn scanned(files: &[&str]) -> (Setup, Root) {
    let setup = Setup::new();
    for file in files {
        setup.write(file, "harmless text");
    }
    let root = setup.add();
    setup.scan(&root);
    (setup, root)
}

fn id(setup: &Setup, name: &str) -> i64 {
    let rows = setup.find(name);
    rows.iter().find(|row| row.name == name).unwrap().id
}

#[test]
fn a_document_opens_and_shows_with_its_exact_path() {
    let names = [
        "top.txt",
        "a/b c/हिन्दी & 100%.txt",
        "a/-o --flag.txt",
        "a/x;y'z.md",
    ];
    let (setup, _) = scanned(&names);
    let notes = Notes::default();
    for name in names {
        let path = setup.files.join(name);
        let short = path.file_name().unwrap().to_str().unwrap();
        let file = id(&setup, short);
        let details = setup.engine.with(|index| index.get_file(file)).unwrap();
        assert!(details.openable && details.created_ms.is_some());
        assert_eq!(details.file.name, short);
        setup.engine.open_file(file, &notes).unwrap();
        setup.engine.reveal_file(file, &notes).unwrap();
        let expected = display(&path);
        assert_eq!(
            notes.take(),
            [format!("open {expected}"), format!("show {expected}")]
        );
    }
}

#[test]
fn programs_and_scripts_are_shown_but_never_opened() {
    let names = [
        "tool.exe",
        "TOOL2.EXE",
        "run.bat",
        "run.cmd",
        "run.ps1",
        "run.vbs",
        "run.js",
        "run.py",
        "setup.msi",
        "link.lnk",
        "site.url",
        "keys.reg",
        "page.hta",
        "saver.scr",
        "macro.docm",
        "app.jar",
        "disc.iso",
        "holiday.jpg.exe",
        "no type",
    ];
    let (setup, _) = scanned(&names);
    let notes = Notes::default();
    for name in names {
        let file = id(&setup, name);
        let details = setup.engine.with(|index| index.get_file(file)).unwrap();
        assert!(!details.openable, "{name}");
        let error = setup.engine.open_file(file, &notes).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotOpenable, "{name}");
        assert!(notes.take().is_empty());
        setup.engine.reveal_file(file, &notes).unwrap();
        assert_eq!(notes.take().len(), 1, "{name}");
    }
}

/// Windows can hold such names, but its ordinary calls would reach "tool.exe" and "notes.txt" instead.
#[cfg(windows)]
#[test]
fn names_with_dots_or_spaces_at_the_end_reach_nothing_else() {
    let setup = Setup::new();
    setup.write("tool.exe", "x");
    setup.write("notes.txt", "x");
    let exact = fs::canonicalize(&setup.files).unwrap();
    let tricks = ["tool.exe.", "notes.txt ", "notes.txt."];
    for name in tricks {
        fs::write(exact.join(name), "x").unwrap();
    }
    fs::create_dir(exact.join("folder.")).unwrap();
    fs::write(exact.join("folder.").join("inside.txt"), "x").unwrap();
    let root = setup.add();
    setup.scan(&root);
    let notes = Notes::default();
    for name in [&tricks[..], &["inside.txt"]].concat() {
        let file = id(&setup, name);
        let open = setup.engine.open_file(file, &notes).unwrap_err();
        assert_eq!(open.code, ErrorCode::NotOpenable, "{name:?}");
        assert!(setup.engine.reveal_file(file, &notes).is_err(), "{name:?}");
        assert!(notes.take().is_empty());
    }
    // Left in place, ordinary clean-up could not delete them.
    for name in tricks {
        fs::remove_file(exact.join(name)).unwrap();
    }
    fs::remove_dir_all(exact.join("folder.")).unwrap();
}

#[test]
fn a_file_or_folder_that_changed_since_the_scan_is_refused() {
    let (setup, root) = scanned(&[
        "gone.txt",
        "kept/inside.txt",
        "deep/er/file.txt",
        "was file.txt",
    ]);
    let outside = setup.temp.path().join("outside");
    fs::create_dir_all(outside.join("er")).unwrap();
    for name in ["inside.txt", "file.txt", "er/file.txt"] {
        fs::write(outside.join(name), "not approved").unwrap();
    }

    let gone = id(&setup, "gone.txt");
    fs::remove_file(setup.files.join("gone.txt")).unwrap();
    assert_eq!(refused(&setup.engine, gone), ErrorCode::NotFound);

    let folder = id(&setup, "was file.txt");
    fs::remove_file(setup.files.join("was file.txt")).unwrap();
    fs::create_dir(setup.files.join("was file.txt")).unwrap();
    assert_eq!(refused(&setup.engine, folder), ErrorCode::NotAllowed);

    // The file's own folder becomes a link, and then a folder further up.
    let inside = id(&setup, "inside.txt");
    fs::remove_dir_all(setup.files.join("kept")).unwrap();
    link_folder(&setup.files.join("kept"), &outside);
    refused(&setup.engine, inside);
    let deep = id(&setup, "file.txt");
    fs::remove_dir_all(setup.files.join("deep")).unwrap();
    link_folder(&setup.files.join("deep"), &outside);
    assert_eq!(refused(&setup.engine, deep), ErrorCode::NotAllowed);

    // A folder removed from Nearfold takes its files along.
    setup
        .engine
        .with(|index| index.remove_root(root.id))
        .unwrap();
    assert_eq!(refused(&setup.engine, inside), ErrorCode::NotFound);
}

/// Making a link to a file needs a right that not every Windows account has.
#[test]
fn a_file_swapped_for_a_link_is_refused() {
    let (setup, _) = scanned(&["swap.txt"]);
    let file = id(&setup, "swap.txt");
    let target = setup.temp.path().join("target.txt");
    fs::write(&target, "not approved").unwrap();
    let link = setup.files.join("swap.txt");
    fs::remove_file(&link).unwrap();
    // This kind of link can always be made, and takes the file's place just the same.
    link_folder(&link, setup.temp.path());
    assert_eq!(refused(&setup.engine, file), ErrorCode::NotAllowed);
    #[cfg(windows)]
    fs::remove_dir(&link).unwrap();
    #[cfg(unix)]
    fs::remove_file(&link).unwrap();

    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&target, &link);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&target, &link);
    if let Err(error) = made {
        eprintln!("NOT TESTED: links to files cannot be made here: {error}");
        return;
    }
    assert_eq!(refused(&setup.engine, file), ErrorCode::NotAllowed);
}

#[test]
fn a_missing_or_replaced_root_is_refused() {
    let (setup, _) = scanned(&["a.txt"]);
    let file = id(&setup, "a.txt");
    let away = setup.temp.path().join("away");
    fs::rename(&setup.files, &away).unwrap();
    assert_eq!(refused(&setup.engine, file), ErrorCode::Unavailable);
    link_folder(&setup.files, &away);
    assert_eq!(refused(&setup.engine, file), ErrorCode::NotAllowed);
}

#[test]
fn unknown_files_are_refused() {
    let (setup, _) = scanned(&["a.txt"]);
    for id in [0, -1, 999_999, i64::MAX, i64::MIN] {
        assert_eq!(refused(&setup.engine, id), ErrorCode::NotFound);
        let error = setup.engine.with(|index| index.get_file(id)).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
    }
}

/// Marks the file as OneDrive does. The mark alone downloads nothing.
#[cfg(windows)]
#[test]
fn a_file_that_is_only_in_the_cloud_is_not_opened() {
    let (setup, _) = scanned(&["cloud.txt"]);
    let file = id(&setup, "cloud.txt");
    let marked = std::process::Command::new("attrib")
        .arg("+o")
        .arg(setup.files.join("cloud.txt"))
        .status()
        .unwrap();
    assert!(marked.success());
    let notes = Notes::default();
    let error = setup.engine.open_file(file, &notes).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotAllowed);
    assert!(error.message.contains("cloud") && notes.take().is_empty());
    setup.engine.reveal_file(file, &notes).unwrap();
    assert_eq!(notes.take().len(), 1);
}

#[test]
fn only_folders_with_nothing_in_them_are_called_empty() {
    let (setup, _) = scanned(&["full/a.txt", "skipped/node_modules/x.js", "later/gone.txt"]);
    for folder in ["empty", "nest/inner", "hidden", "swapped"] {
        fs::create_dir_all(setup.files.join(folder)).unwrap();
    }
    // A scan leaves both of these out, so only the disk shows that their folders are not empty.
    setup.write("hidden/~$draft.tmp", "x");
    fs::remove_file(setup.files.join("later/gone.txt")).unwrap();
    let root = setup
        .engine
        .with(|index| index.list_roots())
        .unwrap()
        .remove(0);
    setup.scan(&root);
    let list = || {
        let page = setup.engine.list_empty_folders(None).unwrap();
        assert_eq!(page.next_cursor, None);
        let root = format!("{}{}", root.display_path, std::path::MAIN_SEPARATOR);
        page.items
            .into_iter()
            .map(|folder| {
                let path = folder.display_path.replace(&root, "").replace('\\', "/");
                (path, folder.id)
            })
            .collect::<Vec<_>>()
    };
    let names = |list: &[(String, i64)]| list.iter().map(|each| each.0.clone()).collect::<Vec<_>>();
    let found = list();
    assert_eq!(names(&found), ["empty", "later", "nest/inner", "swapped"]);

    let notes = Notes::default();
    setup.engine.reveal_folder(found[0].1, &notes).unwrap();
    assert_eq!(
        notes.take(),
        [format!("show {}", display(&setup.files.join("empty")))]
    );
    // What happened since the scan counts.
    setup.write("empty/new.txt", "x");
    fs::remove_dir(setup.files.join("later")).unwrap();
    fs::remove_dir(setup.files.join("swapped")).unwrap();
    let elsewhere = setup.temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    link_folder(&setup.files.join("swapped"), &elsewhere);
    assert_eq!(names(&list()), ["nest/inner"]);
    for (_, id) in &found[1..] {
        let _ = setup.engine.reveal_folder(*id, &notes);
    }
    assert_eq!(
        notes.take(),
        [format!(
            "show {}",
            display(&setup.files.join("nest").join("inner"))
        )]
    );
}
