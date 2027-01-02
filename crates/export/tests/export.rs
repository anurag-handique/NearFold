//! A made-up index with the real tables. No file named in it exists.

use neofile_export::{Choices, Error, Overwrite, export};
use rusqlite::Connection;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn index() -> Connection {
    let index = Connection::open_in_memory().unwrap();
    index
        .execute_batch(include_str!("../../../docs/schema.sql"))
        .unwrap();
    index
        .execute_batch(
            r#"INSERT INTO scan_roots (id, path, added_ns) VALUES (1, '/made-up', 0);
             INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);
             INSERT INTO files (id, dir_id, name, ext, size, modified_ns, added_scan) VALUES
                 (1, 1, '=cmd "quoted".txt', 'txt', 12, 1000000000, 1),
                 (2, 1, 'gone.txt', 'txt', 3, NULL, 1);
             UPDATE files SET missing_ns = 5 WHERE id = 2;
             INSERT INTO documents (file_id, problem, partial, reader) VALUES (1, NULL, 0, 1);
             INSERT INTO passages (file_id, kind, number, text) VALUES (1, 'lines', 1, 'नमस्ते
second line');
             INSERT INTO file_groups (id, kind, name) VALUES (1, 'tag', 'taxes'), (2, 'collection', 'empty');
             INSERT INTO marked_files (id, file_id, root_path, rel_path, name, size, note)
                 VALUES (1, 1, '/made-up', '', 'a.txt', 12, 'my note');
             INSERT INTO group_files VALUES (1, 1, 0);
             INSERT INTO saved_searches (name, search, in_folder) VALUES ('mine', '{}', 0);
             INSERT INTO scan_jobs (id, root_id, state, kind, started_ns) VALUES (1, 1, 'completed', 'scan', 0);
             INSERT INTO scan_errors (job_id, path, reason) VALUES (1, '/made-up/x', 'in_use');
             INSERT INTO app_settings VALUES ('appearance.theme', 'dark');"#,
        )
        .unwrap();
    index
}

fn everything() -> Choices {
    Choices {
        files: true,
        text: true,
        activity: true,
        marks: true,
        settings: true,
    }
}

fn part(zip: &Path, name: &str) -> Vec<serde_json::Value> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn everything_chosen_is_in_the_file_and_nothing_else() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let changes = Connection::open_in_memory().unwrap();
    changes
        .execute_batch(include_str!("../../core/src/journal.sql"))
        .unwrap();
    changes
        .execute_batch(
            "INSERT INTO changes (id, kind, root, folder, created_ns) VALUES (1, 'type', '/made-up', '', 0);
             INSERT INTO items (change_id, from_path, to_path, size, state)
                 VALUES (1, 'a.txt', 'Text/a.txt', 12, 'moved');",
        )
        .unwrap();
    let index = index();
    let go = AtomicBool::new(false);

    let all = temp.path().join("all.zip");
    let counts = export(
        &index,
        Some(&changes),
        everything(),
        &all,
        &data,
        Overwrite::Refuse,
        &go,
    )
    .unwrap();
    assert_eq!(counts.of("files.jsonl"), Some(2));
    let files = part(&all, "files.jsonl");
    assert_eq!(files[0]["name"], "=cmd \"quoted\".txt");
    assert_eq!(files[0]["modified"], "1970-01-01T00:00:01Z");
    assert_eq!(files[1]["not_found_at_last_scan"], 1);
    assert_eq!(part(&all, "text.jsonl")[0]["text"], "नमस्ते\nsecond line");
    assert_eq!(part(&all, "marked-files.jsonl")[0]["note"], "my note");
    assert_eq!(part(&all, "tags-and-collections.jsonl").len(), 2);
    assert_eq!(part(&all, "saved-searches.jsonl")[0]["name"], "mine");
    assert_eq!(part(&all, "moves.jsonl")[0]["to_path"], "Text/a.txt");
    assert_eq!(part(&all, "skipped.jsonl")[0]["reason"], "in_use");
    assert_eq!(part(&all, "settings.jsonl")[0]["value"], "dark");

    let names = temp.path().join("names.zip");
    let only_files = Choices {
        files: true,
        ..Choices::default()
    };
    export(
        &index,
        None,
        only_files,
        &names,
        &data,
        Overwrite::Refuse,
        &go,
    )
    .unwrap();
    let archive = zip::ZipArchive::new(std::fs::File::open(&names).unwrap()).unwrap();
    let mut held: Vec<String> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    held.sort_unstable();
    assert_eq!(held, ["README.txt", "files.jsonl"]);
}

#[test]
fn a_file_is_replaced_only_after_a_yes() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let target = temp.path().join("mine.zip");
    std::fs::write(&target, "already here").unwrap();
    let index = index();
    let run = |overwrite, cancel: bool| {
        export(
            &index,
            None,
            everything(),
            &target,
            &data,
            overwrite,
            &AtomicBool::new(cancel),
        )
    };
    let left = || {
        let mut names: Vec<_> = std::fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };

    assert!(matches!(run(Overwrite::Refuse, false), Err(Error::Exists)));
    assert!(matches!(
        run(Overwrite::Replace, true),
        Err(Error::Cancelled)
    ));
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "already here");
    assert_eq!(left(), ["data", "mine.zip"], "no unfinished file stays");

    run(Overwrite::Replace, false).unwrap();
    assert!(std::fs::read(&target).unwrap().starts_with(b"PK"));
    assert_eq!(left(), ["data", "mine.zip"]);
}

#[test]
fn places_that_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    std::fs::create_dir_all(data.join("inner")).unwrap();
    std::fs::create_dir(temp.path().join("folder.zip")).unwrap();
    let index = index();
    let run = |target: &Path, choices| {
        export(
            &index,
            None,
            choices,
            target,
            &data,
            Overwrite::Replace,
            &AtomicBool::new(false),
        )
    };
    for target in [
        data.join("x.zip"),
        data.join("inner/x.zip"),
        temp.path().join("x.db"),
        temp.path().join("folder.zip"),
        "relative.zip".into(),
    ] {
        assert!(
            matches!(run(&target, everything()), Err(Error::Refused(_))),
            "{target:?}"
        );
    }
    let fine = temp.path().join("x.zip");
    assert!(matches!(
        run(&fine, Choices::default()),
        Err(Error::Nothing)
    ));
    let missing = temp.path().join("no/x.zip");
    assert!(matches!(run(&missing, everything()), Err(Error::Write(_))));
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed_or_replaced() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path().join("real");
    std::fs::write(&real, "keep").unwrap();
    let link = temp.path().join("link.zip");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let result = export(
        &index(),
        None,
        everything(),
        &link,
        &temp.path().join("data"),
        Overwrite::Replace,
        &AtomicBool::new(false),
    );
    assert!(matches!(result, Err(Error::Refused(_))));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "keep");
}
