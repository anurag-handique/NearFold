//! Exporting, importing and resetting settings.

mod common;

use common::*;
use neofile_core::{ErrorCode, ExclusionKind};
use std::fs;

fn set(setup: &Setup, key: &str, value: &str) {
    setup
        .engine
        .with(|index| index.set_setting(key, value))
        .unwrap();
}

fn all(setup: &Setup) -> (Vec<(&'static str, String)>, Vec<String>, usize) {
    setup
        .engine
        .with(|index| {
            Ok((
                index.get_settings()?.into_iter().collect(),
                index
                    .list_exclusions()?
                    .into_iter()
                    .map(|rule| rule.pattern)
                    .collect(),
                index.list_roots()?.len(),
            ))
        })
        .unwrap()
}

#[test]
fn settings_move_to_another_index_without_names_unless_asked() {
    let from = Setup::new();
    let root = from.add();
    set(&from, "appearance.theme", "dark");
    set(&from, "performance.mode", "eco");
    from.engine
        .with(|index| {
            index.add_exclusion(None, ExclusionKind::DirName, "Private things")?;
            index.add_exclusion(Some(root.id), ExclusionKind::DirName, "Only here")
        })
        .unwrap();
    let plain = from.temp.path().join("plain.json");
    from.engine.export_settings(&plain, false).unwrap();
    let text = fs::read_to_string(&plain).unwrap();
    let place = from.temp.path().file_name().unwrap().to_string_lossy();
    for hidden in ["Private", "Only here", &place, "welcome", "lastScreen"] {
        assert!(!text.contains(hidden), "{hidden}");
    }
    let full = from.temp.path().join("full.json");
    from.engine.export_settings(&full, true).unwrap();
    let text = fs::read_to_string(&full).unwrap();
    assert!(text.contains("Private things") && !text.contains("Only here"));

    let to = Setup::new();
    let before = all(&to);
    let preview = to.engine.read_import(&full).unwrap();
    assert_eq!(all(&to), before, "looking changes nothing");
    let keys: Vec<_> = preview.changes.iter().map(|change| change.key).collect();
    assert_eq!(keys, ["appearance.theme", "performance.mode"]);
    assert_eq!(preview.rules.len(), 1);
    to.engine.apply_import(preview.id, false).unwrap();
    let after = all(&to);
    assert!(after.0.contains(&("appearance.theme", "dark".into())));
    assert!(after.1.contains(&"Private things".to_owned()));
    assert_eq!(after.2, 0, "no folder comes in with a file");
    // A file is used once, and reading it again finds nothing left to do.
    let again = to.engine.apply_import(preview.id, false).unwrap_err();
    assert_eq!(again.code, ErrorCode::NotFound);
    let preview = to.engine.read_import(&full).unwrap();
    assert!(preview.changes.is_empty() && preview.rules.is_empty());
}

#[test]
fn an_import_protects_no_less_unless_that_is_allowed() {
    let setup = Setup::new();
    let file = setup.temp.path().join("weak.json");
    fs::write(
        &file,
        r#"{"format":"neofile-settings","version":1,"settings":
            {"scan.skipHidden":"off","privacy.redactLogs":"off","notify.showNames":"on","appearance.theme":"dark"}}"#,
    )
    .unwrap();
    let value = |key: &str| {
        setup
            .engine
            .with(|index| Ok(index.get_settings()?[key].clone()))
            .unwrap()
    };
    let preview = setup.engine.read_import(&file).unwrap();
    let weaker = preview.changes.iter().filter(|change| change.weaker);
    assert_eq!(weaker.count(), 3);
    setup.engine.apply_import(preview.id, false).unwrap();
    assert_eq!(value("appearance.theme"), "dark");
    assert_eq!(value("scan.skipHidden"), "on");
    assert_eq!(value("privacy.redactLogs"), "on");
    assert_eq!(value("notify.showNames"), "off");
    let preview = setup.engine.read_import(&file).unwrap();
    setup.engine.apply_import(preview.id, true).unwrap();
    assert_eq!(value("scan.skipHidden"), "off");
    assert_eq!(value("privacy.redactLogs"), "off");
}

#[test]
fn a_wrong_file_changes_nothing_and_an_old_file_survives_a_failed_export() {
    let setup = Setup::new();
    let before = all(&setup);
    let folder = setup.temp.path();
    let bad = folder.join("bad.json");
    for text in [
        "not json",
        r#"{"format":"neofile-settings","version":1,"settings":{"appearance.theme":"dark","scan.onOpen":"maybe"}}"#,
    ] {
        fs::write(&bad, text).unwrap();
        assert!(setup.engine.read_import(&bad).is_err());
    }
    assert!(
        setup
            .engine
            .read_import(&folder.join("missing.json"))
            .is_err()
    );
    assert!(setup.engine.read_import(folder).is_err());
    fs::write(&bad, vec![b' '; 300_000]).unwrap();
    assert!(setup.engine.read_import(&bad).is_err());
    assert_eq!(all(&setup), before);

    // Only a .json file, and never in the folder with the index.
    let other = folder.join("letter.docx");
    fs::write(&other, "mine").unwrap();
    assert!(setup.engine.export_settings(&other, false).is_err());
    assert_eq!(fs::read_to_string(&other).unwrap(), "mine");
    let inside = folder.join("data").join("a.json");
    assert!(setup.engine.export_settings(&inside, false).is_err());
    assert!(!inside.exists());
    // Replacing a file, which the system's dialog has asked about, leaves nothing else behind.
    fs::write(&bad, "old").unwrap();
    let count = || fs::read_dir(folder).unwrap().count();
    let files = count();
    setup.engine.export_settings(&bad, false).unwrap();
    assert!(setup.engine.read_import(&bad).unwrap().changes.is_empty());
    assert_eq!(count(), files);
}

#[test]
fn a_reset_keeps_folders_rules_and_the_index() {
    let setup = Setup::with_corpus(200);
    let root = setup.add();
    setup.scan(&root);
    set(&setup, "general.welcomeDone", "on");
    let fresh = all(&setup);
    set(&setup, "appearance.theme", "dark");
    set(&setup, "scan.skipHidden", "off");
    set(&setup, "performance.mode", "performance");
    setup.engine.with(|index| index.reset_settings()).unwrap();
    assert_eq!(all(&setup), fresh);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn copies_of_the_settings_are_written_when_due_and_lead_back() {
    let setup = Setup::new();
    let engine = &setup.engine;
    let set = |key: &str, value: &str| {
        engine.with(|index| index.set_setting(key, value)).unwrap();
    };
    assert!(!engine.back_up_settings_if_due().unwrap());
    set("general.backup", "day");
    set("appearance.theme", "forest");
    assert!(engine.back_up_settings_if_due().unwrap());
    assert!(!engine.back_up_settings_if_due().unwrap());
    // Nothing has changed, so another copy would be the same.
    assert!(!engine.back_up_settings().unwrap());
    let first = engine.list_settings_backups()[0].at_ms;
    set("appearance.theme", "plum");
    let preview = engine.read_settings_backup(first).unwrap();
    assert_eq!(preview.changes.len(), 1);
    assert_eq!(preview.changes[0].to, "forest");
    let settings = engine.apply_import(preview.id, false).unwrap();
    assert_eq!(settings["appearance.theme"], "forest");
    assert!(engine.read_settings_backup(first + 1).is_err());
    engine.forget_settings_backups().unwrap();
    assert!(engine.list_settings_backups().is_empty());
}

#[test]
fn settings_can_be_changed_as_text() {
    let setup = Setup::new();
    let text = setup.engine.settings_text().unwrap();
    assert!(!text.contains("recentList"));
    let changed = text.replace(
        r#""appearance.theme": "system""#,
        r#""appearance.theme": "paper""#,
    );
    let preview = setup.engine.read_settings_text(&changed).unwrap();
    assert_eq!(preview.changes.len(), 1);
    let refused = text.replace("\"system\"", "\"purple\"");
    assert!(setup.engine.read_settings_text(&refused).is_err());
    assert!(
        setup
            .engine
            .read_settings_text(&" ".repeat(300_000))
            .is_err()
    );
}
