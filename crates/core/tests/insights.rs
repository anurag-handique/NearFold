//! The space map, the storage history, suggestions, exports and reports, through the engine.

mod common;

use common::*;
use nearfold_core::{
    Category, ErrorCode, ExportChoices, GroupKind, ReportFormat, SpaceLevel, SuggestionKind,
};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime};

const DAY: Duration = Duration::from_secs(86_400);

fn age(path: &Path, days: u32) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - DAY * days).unwrap();
}

fn part(zip: &Path, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn the_space_map_opens_from_types_to_folders_to_files() {
    let setup = Setup::new();
    setup.write("films/long.mp4", &"x".repeat(600));
    age(&setup.write("films/old/short.mkv", &"x".repeat(300)), 500);
    setup.write("letter.txt", &"x".repeat(100));
    let root = setup.add();
    setup.scan(&root);
    let map = |level| setup.engine.with(|index| index.space_map(level)).unwrap();

    let types = map(SpaceLevel::Types);
    assert_eq!((types.files, types.bytes), (3, 1000));
    assert_eq!((types.items[0].bytes, types.items[0].old_bytes), (900, 300));
    assert!(types.items.iter().all(|item| item.rect.is_some()));
    assert_eq!(map(SpaceLevel::Type(Category::Videos)).items.len(), 2);

    // The numbers go to the interface and back again, as they are written there.
    let open = |map: &nearfold_core::SpaceMap, place: usize| -> SpaceLevel {
        serde_json::from_value(serde_json::to_value(map.items[place].target).unwrap()).unwrap()
    };
    let folders = map(SpaceLevel::Folders);
    let inside = map(open(&folders, 0));
    let labels: Vec<&str> = inside
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect();
    assert_eq!(labels, ["films", "letter.txt"]);
    assert_eq!(map(open(&inside, 0)).bytes, 900);

    let gone = setup
        .engine
        .with(|index| index.space_map(SpaceLevel::Folder(9999)))
        .unwrap_err();
    assert_eq!(gone.code, ErrorCode::NotFound);
}

#[test]
fn history_holds_only_what_scans_measured_and_goes_with_its_folder() {
    let setup = Setup::new();
    let data = setup.temp.path().join("data");
    let file = data.join("history.db");
    let history = || setup.engine.with(|index| index.storage_history()).unwrap();
    assert!(history().months.is_empty());

    setup.write("a.txt", "12345");
    let root = setup.add();
    setup.scan(&root);
    wait_for(|| !history().months.is_empty());
    assert_eq!(history().months[0].bytes, 5);
    assert!(history().months[0].complete && history().folders.is_empty());

    setup.write("b.mp4", "1234567890");
    setup.scan(&root);
    wait_for(|| !history().folders.is_empty());
    let growth = &history().folders[0];
    assert_eq!((growth.files, growth.bytes), (1, 10));
    assert_eq!(growth.most, Some((Category::Videos, 10)));

    setup
        .engine
        .with(|index| index.remove_root(root.id))
        .unwrap();
    assert!(history().months.is_empty());

    // Damage in it is said, does not look like damage in the index, and can be cleared.
    fs::write(
        &file,
        "this is not a database, but it is long enough to look at",
    )
    .unwrap();
    let problem = setup
        .engine
        .with(|index| index.storage_history())
        .unwrap_err();
    assert_eq!(problem.code, ErrorCode::Unavailable);
    let root = setup.add();
    setup.scan(&root);
    assert_eq!(setup.find("").len(), 2);
    setup
        .engine
        .with(|index| index.delete_storage_history())
        .unwrap();
    setup.scan(&root);
    wait_for(|| !history().months.is_empty());

    setup.engine.reset_index(true).unwrap();
    assert!(!file.exists());
}

/// The history is written just after a scan has ended.
fn wait_for(done: impl Fn() -> bool) {
    for _ in 0..2000 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it did not happen");
}

#[test]
fn suggestions_only_list_files_and_change_nothing() {
    let setup = Setup::new();
    age(&setup.write("Downloads/setup.zip", "an old download"), 200);
    setup.write("Downloads/new.zip", "a new download, not listed");
    setup.write("one.txt", "the same text");
    setup.write("two.txt", "the same text");
    let root = setup.add();
    setup.scan(&root);
    let copies = setup.engine.with(|index| index.find_duplicates()).unwrap();
    wait(&setup.engine, copies.id);
    let before = snapshot(&setup.files);

    let found = setup.engine.with(|index| index.suggestions()).unwrap();
    // A new file on a system that keeps the day of creation is not an old download, whatever its date says.
    assert!(
        found
            .iter()
            .any(|one| one.kind == SuggestionKind::ExtraCopies && one.files == 1)
    );
    for suggestion in &found {
        assert!(!format!("{suggestion:?}").to_lowercase().contains("safe"));
        let page = setup
            .engine
            .with(|index| index.list_suggestion(suggestion.kind, None))
            .unwrap();
        assert!(!page.items.is_empty());
        assert!(page.items.iter().all(|entry| entry.name != "new.zip"));
    }
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn an_export_holds_what_was_chosen_and_never_replaces_without_a_question() {
    let setup = Setup::new();
    setup.write("diary.txt", "nobody reads this in an export");
    let root = setup.add();
    setup.scan(&root);
    let out = setup.temp.path().join("out");
    fs::create_dir(&out).unwrap();
    let names = ExportChoices {
        files: true,
        ..Default::default()
    };

    let target = out.join("mine.zip");
    assert!(setup.engine.export_data(&target, names).unwrap());
    assert!(part(&target, "files.jsonl").contains("diary.txt"));
    assert_eq!(
        zip::ZipArchive::new(fs::File::open(&target).unwrap())
            .unwrap()
            .len(),
        2
    );
    setup
        .engine
        .with(|index| index.set_setting("search.contents", "off"))
        .unwrap();
    // The dialog has asked about a file that is there, so this one may be replaced.
    let all = ExportChoices {
        files: true,
        text: true,
        activity: true,
        marks: true,
        settings: true,
    };
    assert!(setup.engine.export_data(&target, all).unwrap());
    assert!(part(&target, "scans.jsonl").contains("completed"));
    assert!(part(&target, "settings.jsonl").contains("search.contents"));
    assert!(
        !fs::read(&target)
            .unwrap()
            .windows(12)
            .any(|bytes| bytes == b"nobody reads")
    );

    let refused = |path: &Path, choices| setup.engine.export_data(path, choices).unwrap_err().code;
    assert_eq!(refused(&out.join("mine.db"), all), ErrorCode::NotAllowed);
    let own = setup.temp.path().join("data").join("mine.zip");
    assert_eq!(refused(&own, all), ErrorCode::NotAllowed);
    assert_eq!(
        refused(&out.join("none.zip"), ExportChoices::default()),
        ErrorCode::InvalidInput
    );
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    // Cancelling when nothing runs is not kept for the next one.
    setup.engine.cancel_export();
    assert!(setup.engine.export_data(&target, names).unwrap());
}

#[test]
fn a_damaged_record_of_moves_does_not_make_the_index_look_damaged() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    let root = setup.add();
    setup.scan(&root);
    fs::write(
        setup.temp.path().join("data").join("changes.db"),
        "this is not a database, but it is long enough to look at",
    )
    .unwrap();
    let target = setup.temp.path().join("log.zip");
    let activity = ExportChoices {
        activity: true,
        ..Default::default()
    };
    let problem = setup.engine.export_data(&target, activity).unwrap_err();
    assert_eq!(problem.code, ErrorCode::Unavailable);
    assert!(!target.exists());
    assert_eq!(setup.find("").len(), 1);
}

#[test]
fn a_report_lists_the_files_and_notes_of_a_collection() {
    let setup = Setup::new();
    setup.write("lease.txt", "the lease");
    let root = setup.add();
    setup.scan(&root);
    let file = setup.find("lease")[0].id;
    let group = setup
        .engine
        .with(|index| {
            let group = index.add_group(GroupKind::Collection, "Office move")?;
            index.set_file_groups(file, &[group], &[], "Ask the landlord")?;
            Ok(group)
        })
        .unwrap();
    let report = |name: &str, files, notes, format| {
        let path = setup.temp.path().join(name);
        setup
            .engine
            .export_report(&path, group, files, notes, format)
            .map(|missing| (path, missing))
    };

    let (path, _) = report("a.md", true, false, ReportFormat::Markdown).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("# Office move") && text.contains("lease.txt"));
    assert!(!text.contains("landlord"));
    let (path, _) = report("a.docx", true, true, ReportFormat::Word).unwrap();
    assert!(part(&path, "word/document.xml").contains("Ask the landlord"));
    let (path, missing) = report("a.pdf", true, true, ReportFormat::Pdf).unwrap();
    assert!(fs::read(path).unwrap().starts_with(b"%PDF-") && missing == 0);

    let code = |result: nearfold_core::Result<_>| result.unwrap_err().code;
    let wrong = report("a.txt", true, true, ReportFormat::Word);
    assert_eq!(code(wrong), ErrorCode::NotAllowed);
    let nothing = report("b.md", false, false, ReportFormat::Markdown);
    assert_eq!(code(nothing), ErrorCode::InvalidInput);
    setup
        .engine
        .with(|index| index.delete_group(group))
        .unwrap();
    let gone = report("c.md", true, true, ReportFormat::Markdown);
    assert_eq!(code(gone), ErrorCode::NotFound);
}
