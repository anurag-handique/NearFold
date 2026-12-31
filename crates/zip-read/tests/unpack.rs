//! ARC-03: unpacking to a folder. Nothing may leave it, and nothing in it may be replaced.

mod common;

use common::*;
use nearfold_extract_office::Reason;
use nearfold_hostile_corpus::all;
use nearfold_zip_read::{Error, Failure, Plan, Problem, UnpackLimits, UnpackReport, plan, unpack};
use std::cell::Cell;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use tempfile::tempdir;

fn plan_all(bytes: &[u8], folder: &Path) -> Result<Plan, Error> {
    let limits = UnpackLimits::default();
    plan(Cursor::new(bytes), folder, &limits, &|| false, &|_, _| true)
}

fn run(bytes: &[u8], plan: &Plan) -> Result<UnpackReport, Error> {
    let limits = UnpackLimits::default();
    unpack(
        Cursor::new(bytes),
        plan,
        None,
        &limits,
        &|| false,
        &mut |_| {},
    )
}

/// Every path below `folder`, sorted, with `/` in between and at the end of folders. Links end in `@`.
fn tree(folder: &Path) -> Vec<String> {
    fn add(folder: &Path, before: &str, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{before}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                found.push(format!("{name}/"));
                add(&entry.path(), &format!("{name}/"), found);
            } else {
                found.push(if kind.is_symlink() { name + "@" } else { name });
            }
        }
    }
    let mut found = Vec::new();
    add(folder, "", &mut found);
    found.sort();
    found
}

fn problems(plan: &Plan) -> Vec<Option<Problem>> {
    plan.items.iter().map(|item| item.problem).collect()
}

#[test]
fn chosen_items_arrive_whole_in_a_new_folder() {
    let home = tempdir().unwrap();
    let target = home.path().join("From backup");
    let large: Vec<u8> = (0..300_000_u32).flat_map(u32::to_le_bytes).collect();
    let bytes = zip(&[
        ("trip/", b""),
        ("trip/day 1/photo.bin", &large),
        ("trip\\चित्र.txt", "पाठ".as_bytes()),
        ("empty/", b""),
        ("other.txt", b"not chosen"),
        ("./older.zip", b"copied, not opened"),
    ]);
    let limits = UnpackLimits::default();
    let chosen = |_: usize, entry: &nearfold_extract_office::ZipEntry| entry.name != "other.txt";
    let plan = plan(Cursor::new(&bytes), &target, &limits, &|| false, &chosen).unwrap();
    // Planning changes nothing.
    assert!(!target.exists() && plan.new_folder);
    assert_eq!(problems(&plan), [None; 5]);
    assert_eq!(plan.size, large.len() as u64 + 9 + 18);

    let mut seen = 0;
    let report = unpack(
        Cursor::new(&bytes),
        &plan,
        None,
        &limits,
        &|| false,
        &mut |bytes| {
            assert!(bytes >= seen);
            seen = bytes;
        },
    )
    .unwrap();
    assert_eq!(seen, plan.size);
    assert_eq!(report.written, [0, 1, 2, 3, 5]);
    assert_eq!(report.folders, ["", "trip", "trip/day 1", "empty"]);
    assert!(report.failed.is_empty() && report.stopped.is_none());
    assert_eq!(
        tree(&target),
        [
            "empty/",
            "older.zip",
            "trip/",
            "trip/day 1/",
            "trip/day 1/photo.bin",
            "trip/चित्र.txt"
        ]
    );
    assert_eq!(
        fs::read(target.join("trip/day 1/photo.bin")).unwrap(),
        large
    );
    assert_eq!(
        fs::read_to_string(target.join("trip/चित्र.txt")).unwrap(),
        "पाठ"
    );
}

#[test]
fn existing_files_are_never_replaced() {
    let home = tempdir().unwrap();
    fs::write(home.path().join("a.txt"), "mine").unwrap();
    fs::write(home.path().join("folder"), "a file").unwrap();
    fs::create_dir(home.path().join("b.txt")).unwrap();
    let bytes = zip(&[
        ("a.txt", b"theirs"),
        ("folder/x.txt", b"x"),
        ("b.txt", b"b"),
        ("late.txt", b"theirs"),
        ("new.txt", b"new"),
    ]);
    let plan = plan_all(&bytes, home.path()).unwrap();
    let expected = [
        Some(Problem::Exists),
        Some(Problem::Blocked),
        Some(Problem::Exists),
        None,
        None,
    ];
    assert_eq!(problems(&plan), expected);
    assert_eq!(plan.size, 9);
    // One more appears after the person saw the plan.
    fs::write(home.path().join("late.txt"), "mine too").unwrap();
    let report = run(&bytes, &plan).unwrap();
    assert_eq!(report.written, [4]);
    assert_eq!(report.failed[3], (3, Failure::Problem(Problem::Exists)));
    assert_eq!(
        fs::read_to_string(home.path().join("a.txt")).unwrap(),
        "mine"
    );
    assert_eq!(
        fs::read_to_string(home.path().join("late.txt")).unwrap(),
        "mine too"
    );
    assert_eq!(
        tree(home.path()),
        ["a.txt", "b.txt/", "folder", "late.txt", "new.txt"]
    );
}

#[test]
fn items_for_one_place_are_all_left_out() {
    let home = tempdir().unwrap();
    let bytes = zip(&[
        ("a.txt", b"1"),
        ("A.TXT", b"2"),
        ("./b.txt", b"3"),
        ("b.txt", b"4"),
        ("c", b"5"),
        ("C/d.txt", b"6"),
        ("e/", b""),
        ("E/", b""),
    ]);
    let plan = plan_all(&bytes, home.path()).unwrap();
    let same = Some(Problem::SameName);
    assert_eq!(
        problems(&plan),
        [same, same, same, same, same, None, None, None]
    );
    let report = run(&bytes, &plan).unwrap();
    assert_eq!(report.written.len(), 3);
}

/// The central promise: whatever the ZIP says, nothing appears outside the folder.
#[test]
fn nothing_in_the_corpus_leaves_the_folder() {
    for file in all() {
        let home = tempdir().unwrap();
        let target = home.path().join("around/target");
        fs::create_dir_all(&target).unwrap();
        let Ok(plan) = plan_all(&file.bytes, &target) else {
            assert_eq!(tree(home.path()), ["around/", "around/target/"], "{file:?}");
            continue;
        };
        for item in &plan.items {
            assert!(item.problem.is_some() || !item.path.is_empty(), "{file:?}");
            let named = file
                .unsafe_names
                .iter()
                .any(|name| name.replace('\\', "/") == item.path);
            assert!(!named || item.problem.is_some(), "{file:?}");
        }
        let report = run(&file.bytes, &plan).unwrap();
        assert_eq!(
            report.written.len() + report.failed.len(),
            plan.items.len(),
            "{file:?}"
        );
        let found = tree(home.path());
        assert!(
            found
                .iter()
                .all(|path| "around/target/".starts_with(path.as_str())
                    || path.starts_with("around/target/") && !path.ends_with('@')),
            "{file:?}: {found:?}"
        );
        // Exactly what was reported, and nothing half-written.
        let files = found.iter().filter(|path| !path.ends_with('/')).count();
        let folders = plan
            .items
            .iter()
            .filter(|item| item.folder && item.problem.is_none())
            .count();
        assert_eq!(files + folders, report.written.len(), "{file:?}");
    }
}

#[test]
fn hostile_items_and_their_reasons() {
    let corpus = all();
    let outcome = |path: &str| {
        let home = tempdir().unwrap();
        let file = corpus.iter().find(|file| file.path == path).unwrap();
        let plan = plan_all(&file.bytes, home.path()).unwrap();
        run(&file.bytes, &plan).unwrap()
    };
    let last = |path: &str| outcome(path).failed.last().unwrap().1;
    let problem = Failure::Problem;
    for path in [
        "zip/path-parent.zip",
        "zip/path-stream.zip",
        "zip/path-reserved-name.zip",
        "zip/name-reversed.zip",
    ] {
        assert_eq!(last(path), problem(Problem::UnsafeName), "{path}");
    }
    assert_eq!(last("zip/marked-encrypted.zip"), problem(Problem::Password));
    assert_eq!(last("zip/deep-folders.zip"), problem(Problem::TooLong));
    assert_eq!(
        last("zip/wrong-checksum.zip"),
        Failure::Zip(Reason::Damaged)
    );
    assert_eq!(
        last("zip/unknown-method.zip"),
        Failure::Zip(Reason::Unsupported)
    );
    assert_eq!(last("zip/two-names.zip"), Failure::Zip(Reason::Damaged));
    assert_eq!(outcome("zip/same-name-twice.zip").failed.len(), 2);
    // The link is not made, so what lies behind it lands in an ordinary folder.
    let report = outcome("zip/link-outside.zip");
    assert_eq!(report.failed, [(0, problem(Problem::Link))]);
    assert_eq!(report.folders, ["link"]);
}

#[test]
fn an_item_larger_than_it_claims_leaves_nothing_behind() {
    let home = tempdir().unwrap();
    let mut bytes = zip(&[("a.txt", &[b'a'; 500_000])]);
    claim(&mut bytes, 100_000);
    let plan = plan_all(&bytes, home.path()).unwrap();
    let report = run(&bytes, &plan).unwrap();
    assert_eq!(report.failed, [(0, Failure::Zip(Reason::Damaged))]);
    assert!(tree(home.path()).is_empty());
}

#[test]
fn a_changed_zip_is_refused() {
    let home = tempdir().unwrap();
    let plan = plan_all(&zip(&[("a.txt", b"seen")]), home.path()).unwrap();
    for other in [
        zip(&[("b.txt", b"seen")]),
        zip(&[("a.txt", b"longer")]),
        zip(&[]),
    ] {
        assert_eq!(run(&other, &plan).unwrap_err(), Error::Changed);
    }
    assert!(tree(home.path()).is_empty());
}

#[test]
fn cancelling_removes_the_unfinished_file_and_keeps_the_others() {
    let home = tempdir().unwrap();
    let bytes = zip(&[
        ("1.txt", b"done"),
        ("2.bin", &[7; 1 << 20]),
        ("3.txt", b"never"),
    ]);
    let plan = plan_all(&bytes, home.path()).unwrap();
    let stop = Cell::new(false);
    let limits = UnpackLimits::default();
    let report = unpack(
        Cursor::new(&bytes),
        &plan,
        None,
        &limits,
        &|| stop.get(),
        &mut |bytes| {
            stop.set(bytes > 4);
        },
    )
    .unwrap();
    assert_eq!(
        (report.written, report.stopped),
        (vec![0], Some(Reason::Cancelled))
    );
    assert_eq!(tree(home.path()), ["1.txt"]);
}

#[test]
fn folders_that_cannot_be_used() {
    let home = tempdir().unwrap();
    let bytes = zip(&[("a.txt", b"a")]);
    fs::write(home.path().join("file"), "x").unwrap();
    for folder in ["file", "missing/below", "ends in dot.", "a:b"] {
        let result = plan_all(&bytes, &home.path().join(folder));
        assert_eq!(result.unwrap_err(), Error::Folder, "{folder}");
    }
    assert_eq!(
        plan_all(&bytes, Path::new("relative")).unwrap_err(),
        Error::Folder
    );
    let limits = UnpackLimits {
        bytes: 0,
        ..UnpackLimits::default()
    };
    let result = plan(
        Cursor::new(&bytes),
        home.path(),
        &limits,
        &|| false,
        &|_, _| true,
    );
    assert_eq!(result.unwrap_err(), Error::Zip(Reason::TooLarge));
    // Something took the place of the new folder after the plan.
    let plan = plan_all(&bytes, &home.path().join("new")).unwrap();
    fs::create_dir(home.path().join("new")).unwrap();
    assert_eq!(run(&bytes, &plan).unwrap_err(), Error::Folder);
}

/// Makes `link` lead to the folder `to`. On Windows a junction, which needs no special rights.
fn link(to: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, to])
            .output()
            .unwrap();
        assert!(made.status.success());
    }
}

#[test]
fn links_inside_the_folder_are_not_followed() {
    let home = tempdir().unwrap();
    let (target, outside) = (home.path().join("target"), home.path().join("outside"));
    fs::create_dir(&target).unwrap();
    fs::create_dir(&outside).unwrap();
    link(&outside, &target.join("sub"));
    let bytes = zip(&[("sub/a.txt", b"a"), ("late/b.txt", b"b")]);
    let plan = plan_all(&bytes, &target).unwrap();
    assert_eq!(problems(&plan), [Some(Problem::Blocked), None]);
    // The second link appears after the plan.
    link(&outside, &target.join("late"));
    let report = run(&bytes, &plan).unwrap();
    assert_eq!(report.failed[1], (1, Failure::Problem(Problem::Blocked)));
    assert!(tree(&outside).is_empty());
}

/// Windows warns before it opens a file from the internet. That must survive unpacking.
#[cfg(windows)]
#[test]
fn the_internet_mark_is_passed_on() {
    use nearfold_zip_read::Mark;
    let home = tempdir().unwrap();
    let source = home.path().join("source.zip");
    let bytes = zip(&[("a.txt", b"a")]);
    fs::write(&source, &bytes).unwrap();
    assert_eq!(Mark::of(&source), None);
    let text = "[ZoneTransfer]\r\nZoneId=3\r\n";
    fs::write(home.path().join("source.zip:Zone.Identifier"), text).unwrap();
    let mark = Mark::of(&source).unwrap();
    let plan = plan_all(&bytes, &home.path().join("out")).unwrap();
    let limits = UnpackLimits::default();
    let report = unpack(
        Cursor::new(&bytes),
        &plan,
        Some(&mark),
        &limits,
        &|| false,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!((report.written, report.unmarked), (vec![0], 0));
    let written = home.path().join("out").join("a.txt");
    assert_eq!(fs::read(&written).unwrap(), b"a");
    assert_eq!(Mark::of(&written), Some(mark));
}
