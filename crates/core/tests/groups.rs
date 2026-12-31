mod common;

use common::*;
use nearfold_core::{ErrorCode, GroupKind, Root, SearchQuery};
use std::fs;
use std::path::Path;

fn id(setup: &Setup, name: &str) -> i64 {
    let rows = setup.find(name);
    assert_eq!(rows.len(), 1, "{name}: {rows:?}");
    rows[0].id
}

fn tag(setup: &Setup, name: &str, tags: &[&str]) {
    let tags: Vec<String> = tags.iter().map(|&tag| tag.to_owned()).collect();
    let file = id(setup, name);
    setup
        .engine
        .with(|index| index.set_file_groups(file, &[], &tags, ""))
        .unwrap();
}

/// "tag: names of its files", in order.
fn groups(setup: &Setup) -> Vec<String> {
    let groups = setup.engine.with(|index| index.list_groups()).unwrap();
    groups
        .into_iter()
        .map(|group| {
            let page = setup
                .engine
                .with(|index| index.list_group_files(group.id, None))
                .unwrap();
            assert_eq!(page.items.len() as i64, group.files);
            let names: Vec<_> = page.items.into_iter().map(|item| item.file.name).collect();
            format!("{}: {}", group.name, names.join(", "))
        })
        .collect()
}

fn add_folder(setup: &Setup, path: &Path) -> Root {
    fs::create_dir_all(path).unwrap();
    setup.engine.with(|index| index.add_root(path)).unwrap()
}

#[test]
fn a_file_can_be_in_several_groups_and_nothing_on_the_disk_changes() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    setup.write("b.txt", "b");
    let root = setup.add();
    setup.scan(&root);
    let before = snapshot(&setup.files);
    let add = |kind, name: &str| setup.engine.with(|index| index.add_group(kind, name));
    let tax = add(GroupKind::Collection, "Tax 2025").unwrap();
    let office = add(GroupKind::Collection, "Office").unwrap();
    assert_eq!(
        add(GroupKind::Collection, "tax 2025").unwrap_err().code,
        ErrorCode::InvalidInput
    );
    // A tag may have the name of a collection.
    add(GroupKind::Tag, "Office").unwrap();

    let set = |name: &str, groups: &[i64], tags: &[&str]| {
        let file = id(&setup, name);
        let tags: Vec<String> = tags.iter().map(|&tag| tag.to_owned()).collect();
        setup
            .engine
            .with(|index| index.set_file_groups(file, groups, &tags, ""))
    };
    set("a.txt", &[tax, office], &["urgent", "URGENT"]).unwrap();
    set("b.txt", &[office], &[]).unwrap();
    assert_eq!(
        groups(&setup),
        [
            "Office: a.txt, b.txt",
            "Tax 2025: a.txt",
            "Office: ",
            "urgent: a.txt"
        ]
    );
    let details = setup
        .engine
        .with(|index| index.get_file(id(&setup, "a.txt")))
        .unwrap();
    let names: Vec<_> = details.groups.iter().map(|group| &group.name).collect();
    assert_eq!(names, ["Office", "Tax 2025", "urgent"]);

    // Saving again replaces the choice. A group that is gone changes nothing at all.
    assert_eq!(
        set("a.txt", &[999], &["new"]).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(groups(&setup).len(), 4);
    set("a.txt", &[office], &[]).unwrap();
    let b = id(&setup, "b.txt");
    setup
        .engine
        .with(|index| index.take_out_of_group(office, b))
        .unwrap();
    assert_eq!(groups(&setup)[0], "Office: a.txt");
    setup
        .engine
        .with(|index| {
            index.rename_group(office, "Move")?;
            index.delete_group(tax)
        })
        .unwrap();
    assert_eq!(groups(&setup), ["Move: a.txt", "Office: ", "urgent: "]);
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn tags_survive_renames_moves_edits_and_replacement() {
    let setup = Setup::new();
    for name in [
        "rename.txt",
        "move.txt",
        "edit.txt",
        "replace.txt",
        "whole/in.txt",
    ] {
        setup.write(name, name);
    }
    let root = setup.add();
    setup.scan(&root);
    for name in [
        "rename.txt",
        "move.txt",
        "edit.txt",
        "replace.txt",
        "in.txt",
    ] {
        tag(&setup, name, &[name]);
    }
    let at = |name: &str| setup.files.join(name);
    fs::rename(at("rename.txt"), at("renamed.txt")).unwrap();
    fs::create_dir(at("place")).unwrap();
    fs::rename(at("move.txt"), at("place/move.txt")).unwrap();
    // Renamed and then written to, before a scan saw either.
    fs::rename(at("edit.txt"), at("edited.txt")).unwrap();
    let longer = fs::OpenOptions::new().append(true).open(at("edited.txt"));
    std::io::Write::write_all(&mut longer.unwrap(), b" and more").unwrap();
    // As programs save: a new file takes the place of the old one.
    fs::write(at("new"), "replaced").unwrap();
    fs::rename(at("new"), at("replace.txt")).unwrap();
    fs::rename(at("whole"), at("place/whole")).unwrap();
    for _ in 0..3 {
        setup.scan(&root);
        assert_eq!(
            groups(&setup),
            [
                "edit.txt: edited.txt",
                "in.txt: in.txt",
                "move.txt: move.txt",
                "rename.txt: renamed.txt",
                "replace.txt: replace.txt",
            ]
        );
    }
}

#[test]
fn tags_follow_a_file_to_another_folder_in_either_order() {
    for new_first in [false, true] {
        let setup = Setup::new();
        setup.write("mine.txt", "mine");
        let first = setup.add();
        let other = setup.temp.path().join("other");
        let second = add_folder(&setup, &other);
        setup.scan(&first);
        setup.scan(&second);
        tag(&setup, "mine.txt", &["keep"]);
        fs::rename(setup.files.join("mine.txt"), other.join("moved.txt")).unwrap();
        let order = if new_first {
            [&second, &first]
        } else {
            [&first, &second]
        };
        for _ in 0..2 {
            for root in order {
                setup.scan(root);
            }
            assert_eq!(groups(&setup), ["keep: moved.txt"], "{new_first}");
        }
    }
}

#[test]
fn a_file_that_comes_back_has_its_tags_again() {
    let setup = Setup::new();
    let path = setup.write("deep/away.txt", "x");
    let root = setup.add();
    setup.scan(&root);
    tag(&setup, "away.txt", &["keep"]);
    fs::remove_file(&path).unwrap();
    for _ in 0..3 {
        setup.scan(&root);
        assert_eq!(groups(&setup), ["keep: "]);
    }
    setup.write("deep/away.txt", "restored from a backup");
    setup.scan(&root);
    assert_eq!(groups(&setup), ["keep: away.txt"]);
}

#[test]
fn removing_a_folder_forgets_which_files_had_tags() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    let root = setup.add();
    setup.scan(&root);
    tag(&setup, "a.txt", &["keep"]);
    setup
        .engine
        .with(|index| index.remove_root(root.id))
        .unwrap();
    assert_eq!(groups(&setup), ["keep: "]);
    let root = setup.add();
    setup.scan(&root);
    assert_eq!(groups(&setup), ["keep: "]);
}

fn note(setup: &Setup, name: &str, note: &str) {
    let file = id(setup, name);
    let set = |index: &nearfold_core::Index| index.set_file_groups(file, &[], &[], note);
    setup.engine.with(set).unwrap();
}

fn found(setup: &Setup, text: &str) -> Vec<String> {
    let query = SearchQuery {
        text: text.into(),
        ..SearchQuery::default()
    };
    let files = find(&setup.engine, &query);
    files.into_iter().map(|file| file.name).collect()
}

fn note_of(setup: &Setup, name: &str) -> (bool, Option<String>) {
    let file = id(setup, name);
    let details = setup.engine.with(|index| index.get_file(file)).unwrap();
    (details.bookmarked, details.note)
}

#[test]
fn a_file_is_found_by_the_words_of_its_note() {
    let setup = Setup::new();
    setup.write("laptop.pdf", "a");
    setup.write("other.pdf", "b");
    let root = setup.add();
    setup.scan(&root);
    let before = snapshot(&setup.files);
    note(
        &setup,
        "laptop.pdf",
        "  Warranty runs until\r\nNovember. ÄRGER 100%  ",
    );
    let kept = "Warranty runs until\nNovember. ÄRGER 100%";
    assert_eq!(note_of(&setup, "laptop.pdf"), (false, Some(kept.into())));
    // Every word counts, and each may be in the name, the folder or the note.
    for text in [
        "warranty",
        "WARRANTY november",
        "laptop warranty",
        "ärger",
        "100%",
    ] {
        assert_eq!(found(&setup, text), ["laptop.pdf"], "{text}");
    }
    assert!(found(&setup, "warranty december").is_empty());
    assert_eq!(found(&setup, "pdf"), ["laptop.pdf", "other.pdf"]);
    let long = "x".repeat(10_001);
    let file = id(&setup, "laptop.pdf");
    let error = setup
        .engine
        .with(|index| index.set_file_groups(file, &[], &["new".into()], &long))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(groups(&setup), ["Notes: laptop.pdf"]);
    note(&setup, "laptop.pdf", " \n ");
    assert_eq!(note_of(&setup, "laptop.pdf"), (false, None));
    assert!(found(&setup, "warranty").is_empty());
    assert!(groups(&setup).is_empty());
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn bookmarks_and_notes_follow_their_file_and_are_lists_of_their_own() {
    let setup = Setup::new();
    let path = setup.write("deep/plan.txt", "x");
    setup.write("spare.txt", "y");
    let root = setup.add();
    setup.scan(&root);
    let file = id(&setup, "plan.txt");
    let bookmark = |file, on| setup.engine.with(|index| index.set_bookmark(file, on));
    bookmark(file, true).unwrap();
    bookmark(file, true).unwrap();
    note(&setup, "plan.txt", "ask first");
    assert_eq!(groups(&setup), ["Bookmarks: plan.txt", "Notes: plan.txt"]);
    // Saving the tags of a file leaves its bookmark alone.
    tag(&setup, "spare.txt", &["later"]);
    fs::rename(&path, setup.files.join("renamed.txt")).unwrap();
    setup.scan(&root);
    assert_eq!(
        note_of(&setup, "renamed.txt"),
        (true, Some("ask first".into()))
    );

    let lists = setup.engine.with(|index| index.list_groups()).unwrap();
    let (marks, notes) = (lists[0].id, lists[1].id);
    let page = setup
        .engine
        .with(|index| index.list_group_files(notes, None));
    assert_eq!(page.unwrap().items[0].note.as_deref(), Some("ask first"));
    for list in [marks, notes] {
        let renamed = setup.engine.with(|index| index.rename_group(list, "Mine"));
        assert_eq!(renamed.unwrap_err().code, ErrorCode::NotFound);
        setup.engine.with(|index| index.delete_group(list)).unwrap();
    }
    for kind in [GroupKind::Bookmarks, GroupKind::Notes] {
        let made = setup.engine.with(|index| index.add_group(kind, "Mine"));
        assert_eq!(made.unwrap_err().code, ErrorCode::InvalidInput);
    }
    let file = id(&setup, "renamed.txt");
    let take_out = |list| {
        setup
            .engine
            .with(|index| index.take_out_of_group(list, file))
    };
    take_out(marks).unwrap();
    take_out(notes).unwrap();
    assert_eq!(
        note_of(&setup, "renamed.txt"),
        (false, Some("ask first".into()))
    );
    assert_eq!(bookmark(9999, true).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_note_written_at_the_new_place_joins_the_old_one() {
    let setup = Setup::new();
    let (one, two) = (setup.files.join("one"), setup.files.join("two"));
    let (one_root, two_root) = (add_folder(&setup, &one), add_folder(&setup, &two));
    let path = setup.write("one/away.txt", "x");
    setup.scan(&one_root);
    note(&setup, "away.txt", "first");
    let file = id(&setup, "away.txt");
    let bookmark = setup.engine.with(|index| index.set_bookmark(file, true));
    bookmark.unwrap();
    // The folder it went to is scanned first, so for a while the file has two entries.
    fs::rename(&path, two.join("moved.txt")).unwrap();
    setup.scan(&two_root);
    note(&setup, "moved.txt", "second");
    for _ in 0..3 {
        setup.scan(&one_root);
    }
    let both = Some("first\nsecond".to_owned());
    assert_eq!(note_of(&setup, "moved.txt"), (true, both));
}
