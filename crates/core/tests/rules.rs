//! File rules (ORG-06). A rule is off until its preview was seen, and nothing moves without approval.

mod common;

use common::*;
use nearfold_core::{ErrorCode, JobState, Root, RuleAction, RuleChoices, RuleSuggestions, SortBy};
use std::fs;

fn start() -> (Setup, Root) {
    let setup = Setup::new();
    setup.write("Inbox/old invoice.pdf", "old");
    setup.write("Inbox/note.txt", "note");
    setup.write("Inbox/Deep/invoice deep.pdf", "deep");
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    (setup, root)
}

fn folder(setup: &Setup, end: &str) -> i64 {
    let folders = setup.engine.with(|index| index.rule_folders()).unwrap();
    let found = folders.iter().find(|one| one.display_path.ends_with(end));
    found.unwrap().id
}

fn invoices(setup: &Setup) -> RuleChoices {
    RuleChoices {
        name: "Invoices".into(),
        folder: folder(setup, "Inbox"),
        below: false,
        changed: false,
        types: vec![".PDF ".into()],
        name_words: vec!["invoice".into()],
        text_words: Vec::new(),
        larger_than: None,
        smaller_than: None,
        action: RuleAction::Move {
            to: "Papers/Invoices".into(),
        },
    }
}

fn turn_on(setup: &Setup, choices: &RuleChoices) -> i64 {
    let id = setup
        .engine
        .with(|index| index.save_rule(None, choices))
        .unwrap();
    let preview = setup.engine.preview_rule(choices).unwrap();
    setup.engine.turn_rule_on(id, preview.id).unwrap();
    id
}

fn suggestions(setup: &Setup, root: &Root) -> RuleSuggestions {
    setup.engine.rule_suggestions(root.id).unwrap()
}

#[test]
fn a_rule_is_off_until_exactly_this_rule_was_previewed() {
    let (setup, root) = start();
    let engine = &setup.engine;
    let choices = invoices(&setup);
    let before = snapshot(&setup.files);
    let id = engine
        .with(|index| index.save_rule(None, &choices))
        .unwrap();
    let list = || engine.with(|index| index.list_rules()).unwrap();
    assert!(!list().rules[0].on && list().roots.is_empty());
    assert_eq!(
        engine.turn_rule_on(id, 1).unwrap_err().code,
        ErrorCode::NotFound
    );
    let other = RuleChoices {
        below: true,
        ..choices.clone()
    };
    let preview = engine.preview_rule(&other).unwrap();
    assert_eq!(preview.matches, 2);
    assert!(engine.turn_rule_on(id, preview.id).is_err());

    let preview = engine.preview_rule(&choices).unwrap();
    assert_eq!(preview.files.len(), 1);
    assert_eq!(preview.files[0].name, "old invoice.pdf");
    assert!(
        preview.files[0]
            .new_folder
            .as_ref()
            .unwrap()
            .ends_with("Invoices")
    );
    engine.turn_rule_on(id, preview.id).unwrap();
    let saved = list().rules.remove(0);
    assert!(saved.on && saved.problems.is_empty());
    assert_eq!(list().roots[0].id, root.id);
    // What was there already is not suggested, and saving without a change leaves it on.
    assert!(suggestions(&setup, &root).plan.items.is_empty());
    engine
        .with(|index| index.save_rule(Some(id), &saved.choices))
        .unwrap();
    assert!(list().rules[0].on);
    engine
        .with(|index| index.save_rule(Some(id), &other))
        .unwrap();
    assert!(!list().rules[0].on, "a changed rule is off");
    engine.with(|index| index.delete_rule(id)).unwrap();
    assert!(list().rules.is_empty());
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn suggestions_move_only_after_approval_and_undo_does_not_bring_them_back() {
    let (setup, root) = start();
    let engine = &setup.engine;
    turn_on(&setup, &invoices(&setup));
    let new = setup.write("Inbox/new invoice.pdf", "new");
    setup.write("Inbox/picture.png", "x");
    setup.scan(&root);
    let before = snapshot(&setup.files);
    let found = suggestions(&setup, &root);
    assert_eq!(found.plan.by, SortBy::Rules);
    assert_eq!(found.plan.items.len(), 1);
    assert_eq!(found.plan.items[0].folder, "Inbox");
    assert_eq!(found.files[0].rule, "Invoices");
    assert_eq!(snapshot(&setup.files), before, "a suggestion moves nothing");

    let job = engine.approve_moves(found.plan.id, &[0]).unwrap();
    assert_eq!(wait(engine, job.id).state, JobState::Completed);
    let moved = setup.files.join("Papers/Invoices/new invoice.pdf");
    assert!(moved.exists() && !new.exists());
    setup.scan(&root);
    assert!(suggestions(&setup, &root).plan.items.is_empty());

    let change = engine.list_changes(None).unwrap().items.remove(0);
    assert_eq!(change.by, SortBy::Rules);
    let job = engine.undo_change(change.id).unwrap();
    wait(engine, job.id);
    setup.scan(&root);
    assert_eq!(snapshot(&setup.files), before);
    assert!(!setup.files.join("Papers").exists());
    assert!(
        suggestions(&setup, &root).plan.items.is_empty(),
        "the person has said no by undoing"
    );
}

#[test]
fn a_new_name_is_a_change_like_any_other_and_files_can_be_dismissed() {
    let (setup, root) = start();
    let engine = &setup.engine;
    let renames = RuleChoices {
        name: "Mark".into(),
        types: vec!["txt".into()],
        name_words: Vec::new(),
        action: RuleAction::Rename {
            name: "seen {name}".into(),
        },
        ..invoices(&setup)
    };
    turn_on(&setup, &renames);
    let tells = RuleChoices {
        name: "Look".into(),
        action: RuleAction::Tell,
        ..renames.clone()
    };
    turn_on(&setup, &tells);
    setup.write("Inbox/a.txt", "a");
    setup.write("Inbox/seen b.txt", "b");
    // Taken on the disk, and not in the index.
    setup.scan(&root);
    setup.write("Inbox/seen a.txt", "other");
    let found = suggestions(&setup, &root);
    assert_eq!(found.plan.items.len(), 1, "one has that name already");
    assert_eq!(found.plan.items[0].new_name, "seen a (2).txt");
    assert!(found.plan.items[0].renamed);
    assert_eq!(found.told.len(), 2);
    let job = engine.approve_moves(found.plan.id, &[0]).unwrap();
    wait(engine, job.id);
    assert_eq!(
        fs::read_to_string(setup.files.join("Inbox/seen a (2).txt")).unwrap(),
        "a"
    );
    assert_eq!(
        fs::read_to_string(setup.files.join("Inbox/seen a.txt")).unwrap(),
        "other"
    );
    setup.scan(&root);
    let told: Vec<i64> = suggestions(&setup, &root)
        .told
        .iter()
        .map(|one| one.file.id)
        .collect();
    assert!(!told.is_empty());
    engine
        .with(|index| index.dismiss_rule_files(&told))
        .unwrap();
    assert!(suggestions(&setup, &root).told.is_empty());
}

#[test]
fn a_rule_cannot_leave_its_approved_folder_and_unread_text_is_said() {
    let (setup, _) = start();
    let engine = &setup.engine;
    for to in ["../x", "/etc", "C:/x", "a/../../b", "", "Inbox"] {
        let wrong = RuleChoices {
            action: RuleAction::Move { to: to.into() },
            ..invoices(&setup)
        };
        let saved = engine.with(|index| index.save_rule(None, &wrong));
        // Up from the folder that the rule looks in is allowed, as long as it stays in the approved one.
        assert_eq!(saved.is_ok(), to.is_empty(), "{to}");
    }
    let by_text = RuleChoices {
        text_words: vec!["total".into()],
        ..invoices(&setup)
    };
    let preview = engine.preview_rule(&by_text).unwrap();
    assert_eq!((preview.matches, preview.unknown), (0, 1));
}

#[test]
fn a_rebuilt_index_keeps_the_rules_switched_off() {
    let (setup, root) = start();
    turn_on(&setup, &invoices(&setup));
    setup
        .engine
        .with(|index| index.set_watched(root.id, true))
        .unwrap();
    let Setup { engine, temp, .. } = setup;
    drop(engine);
    damage(&temp.path().join("data/index.db"), "files");
    let engine = open(temp.path());
    for _ in 0..2 {
        let _ = engine.with(|index| index.search_files(&Default::default()));
    }
    engine.rebuild_index(true).unwrap();
    let rules = engine.with(|index| index.list_rules()).unwrap();
    assert_eq!(rules.rules.len(), 1);
    assert!(!rules.rules[0].on && rules.roots.is_empty());
    assert!(engine.with(|index| index.list_roots()).unwrap()[0].watched);
}
