mod common;

use common::*;
use nearfold_core::{ErrorCode, GroupKind, Root};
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
        .with(|index| index.set_file_groups(file, &[], &tags))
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
            .with(|index| index.set_file_groups(file, groups, &tags))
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
