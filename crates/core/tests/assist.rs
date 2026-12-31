//! Plans for what an AI model suggested, and what a model may read. No model runs here: these tests hand over
//! places and names as a model could write them, good ones and bad ones.

mod common;

use common::*;
use nearfold_core::{ErrorCode, JobState, NewPlace, Plan, ScanJob, SortBy, TextOf};
use std::fs;
use std::time::{Duration, Instant};

fn setup() -> (Setup, i64) {
    let setup = Setup::new();
    for name in [
        "a.pdf",
        "b.pdf",
        "tool.exe",
        "Home/lease.pdf",
        "Bills/a.pdf",
    ] {
        setup.write(name, &format!("contents of {name}"));
    }
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    let top = setup.engine.folders_named(&[], 10).unwrap()[0].0;
    (setup, top)
}

fn place(setup: &Setup, name: &str, folder: Option<&str>, new_name: Option<&str>) -> NewPlace {
    NewPlace {
        file: setup.find(name)[0].id,
        folder: folder.map(str::to_owned),
        name: new_name.map(str::to_owned),
    }
}

fn approve(setup: &Setup, plan: &Plan) -> ScanJob {
    let numbers: Vec<i64> = plan
        .items
        .iter()
        .filter(|item| item.problem.is_none())
        .map(|item| item.number)
        .collect();
    let job = setup.engine.approve_moves(plan.id, &numbers).unwrap();
    wait(&setup.engine, job.id)
}

#[test]
fn a_suggested_place_changes_nothing_until_it_is_approved_and_can_be_undone() {
    let (setup, top) = setup();
    let before = on_disk(&setup.files);
    let plan = setup
        .engine
        .plan_places(top, &[place(&setup, "b.pdf", Some("Papers/2025"), None)])
        .unwrap();
    assert_eq!(plan.by, SortBy::Suggested);
    assert_eq!(plan.items[0].new_folder, "Papers/2025");
    assert_eq!(on_disk(&setup.files), before);

    let job = approve(&setup, &plan);
    assert_eq!(job.state, JobState::Completed);
    let moved = setup.files.join("Papers/2025/b.pdf");
    assert_eq!(fs::read_to_string(&moved).unwrap(), "contents of b.pdf");
    assert!(!setup.files.join("b.pdf").exists());

    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    let undone = setup.engine.undo_change(change).unwrap();
    assert_eq!(wait(&setup.engine, undone.id).state, JobState::Completed);
    assert_eq!(on_disk(&setup.files), before);
}

#[test]
fn a_taken_name_gets_a_number_and_never_replaces_a_file() {
    let (setup, top) = setup();
    let a = setup
        .find("a.pdf")
        .into_iter()
        .find(|file| !file.display_folder.ends_with("Bills"))
        .unwrap();
    let to_bills = NewPlace {
        file: a.id,
        folder: Some("Bills".into()),
        name: None,
    };
    let plan = setup.engine.plan_places(top, &[to_bills]).unwrap();
    assert!(plan.items[0].renamed);
    assert_eq!(plan.items[0].new_name, "a (2).pdf");
    approve(&setup, &plan);
    let read = |name: &str| fs::read_to_string(setup.files.join(name)).unwrap();
    assert_eq!(read("Bills/a.pdf"), "contents of Bills/a.pdf");
    assert_eq!(read("Bills/a (2).pdf"), "contents of a.pdf");
}

#[test]
fn names_that_a_model_should_not_write_are_refused() {
    let (setup, top) = setup();
    for (folder, name) in [
        (Some("../outside"), None),
        (Some("/etc"), None),
        (Some("a//b"), None),
        (Some("C:/x"), None),
        (Some("con"), None),
        (None, Some("x/../../b.pdf")),
        (None, Some("b.exe")),
        (None, Some("b")),
        (None, Some(".pdf")),
        (None, Some("b.pdf ")),
        (None, Some("a\u{202e}fdp.pdf")),
        (None, Some("")),
    ] {
        let plan = setup
            .engine
            .plan_places(top, &[place(&setup, "b.pdf", folder, name)])
            .unwrap();
        assert_eq!(
            plan.items[0].problem.as_deref(),
            Some("bad_name"),
            "{folder:?} {name:?}"
        );
        let refused = setup
            .engine
            .approve_moves(plan.id, &[0])
            .map(|job| wait(&setup.engine, job.id));
        assert!(
            refused.is_err() || refused.unwrap().state != JobState::Completed,
            "{folder:?} {name:?}"
        );
        assert!(setup.files.join("b.pdf").exists());
    }
    let long = "x".repeat(5000);
    let plan = setup
        .engine
        .plan_places(top, &[place(&setup, "b.pdf", Some(&long), None)])
        .unwrap();
    assert_eq!(plan.items[0].problem.as_deref(), Some("bad_name"));
}

#[test]
fn a_program_keeps_its_place() {
    let (setup, top) = setup();
    let plan = setup
        .engine
        .plan_places(top, &[place(&setup, "tool.exe", Some("Tools"), None)])
        .unwrap();
    assert_eq!(plan.items[0].problem.as_deref(), Some("keeps_place"));
}

#[test]
fn a_file_moves_only_inside_its_own_folder_and_once() {
    let (setup, top) = setup();
    let other = setup.temp.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("elsewhere.pdf"), "x").unwrap();
    let root = setup.engine.with(|index| index.add_root(&other)).unwrap();
    setup.scan(&root);
    let elsewhere = place(&setup, "elsewhere.pdf", Some("Papers"), None);
    let refused = setup
        .engine
        .plan_places(top, std::slice::from_ref(&elsewhere));
    assert_eq!(refused.unwrap_err().code, ErrorCode::NotFound);

    let home = setup.engine.folders_named(&["home".into()], 10).unwrap();
    let home = home.iter().find(|(_, name)| name == "Home").unwrap().0;
    assert!(setup.engine.plan_into(&[elsewhere.file], home).is_err());
    let b = place(&setup, "b.pdf", None, Some("c.pdf"));
    assert!(
        setup
            .engine
            .plan_places(home, std::slice::from_ref(&b))
            .is_err()
    );
    assert!(
        setup
            .engine
            .plan_places(top, &[b.clone(), b.clone()])
            .is_err()
    );
    assert!(setup.engine.plan_places(top, &[]).is_err());
    assert!(
        setup
            .engine
            .plan_places(top, &vec![b.clone(); 1001])
            .is_err()
    );

    let plan = setup.engine.plan_into(&[b.file], home).unwrap();
    assert_eq!(plan.items[0].new_folder, "Home");
    // The same name again is no change.
    let same = setup.engine.plan_names(vec![(b.file, "b.pdf".into())]);
    assert!(same.unwrap().items.is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_is_never_a_folder_to_move_to() {
    let (setup, top) = setup();
    let outside = setup.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, setup.files.join("Linked")).unwrap();
    for folder in ["Linked", "Linked/below"] {
        let refused = setup
            .engine
            .plan_places(top, &[place(&setup, "b.pdf", Some(folder), None)]);
        assert_eq!(refused.unwrap_err().code, ErrorCode::NotAllowed, "{folder}");
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn a_very_large_folder_is_read_in_part_and_says_so() {
    let setup = Setup::new();
    for number in 0..700 {
        setup.write(&format!("file {number:04}.txt"), "text");
    }
    let root = setup.add();
    setup.scan(&root);
    let top = setup.engine.folders_named(&[], 10).unwrap()[0].0;
    let started = Instant::now();
    let (files, folders, more) = setup.engine.read_loose_files(top, 1000).unwrap();
    assert_eq!((files.len(), folders.len(), more), (500, 0, true));
    assert!(files.iter().all(|file| file.modified.is_some()));
    // No reader ran, so there is no text. That is no error.
    let (text, _) = setup.engine.read_for_summary(&TextOf::Folder(top)).unwrap();
    assert!(text.is_empty());
    let places: Vec<_> = files
        .iter()
        .map(|file| NewPlace {
            file: file.file.id,
            folder: Some("Sorted".into()),
            name: None,
        })
        .collect();
    let plan = setup.engine.plan_places(top, &places).unwrap();
    assert_eq!(plan.items.len(), 500);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(setup.engine.read_for_suggestion(999_999, 100).is_err());
}
