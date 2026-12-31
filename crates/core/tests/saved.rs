mod common;

use common::*;
use nearfold_core::{ErrorCode, Period, SavedChoices, SearchQuery, Sort};

fn invoices(root: Option<i64>) -> SavedChoices {
    SavedChoices {
        text: "invoice".into(),
        file_type: Some("pdf".into()),
        period: Some(Period::Month),
        min_size: Some(1),
        root_id: root,
        sort: Some(Sort::Size),
        descending: true,
        ..SavedChoices::default()
    }
}

#[test]
fn a_saved_search_keeps_its_choices_and_follows_the_files() {
    let setup = Setup::new();
    let root = setup.add();
    setup.write("invoice 1.pdf", "one");
    setup.scan(&root);
    let save = |name: &str, search: &SavedChoices| {
        setup.engine.with(|index| index.save_search(name, search))
    };
    let id = save("  Invoices\tthis  month ", &invoices(Some(root.id))).unwrap();
    save("All", &SavedChoices::default()).unwrap();
    let list = || {
        setup
            .engine
            .with(|index| index.list_saved_searches())
            .unwrap()
    };
    let saved = list();
    assert_eq!(saved[0].name, "All");
    assert_eq!(saved[1].name, "Invoices this month");
    assert_eq!(saved[1].search, invoices(Some(root.id)));

    // What it finds is worked out each time.
    let query = SearchQuery {
        text: saved[1].search.text.clone(),
        extensions: vec!["pdf".into()],
        ..SearchQuery::default()
    };
    let count = || {
        setup
            .engine
            .with(|index| index.count_files(&query))
            .unwrap()
    };
    assert_eq!(count(), 1);
    setup.write("deep/invoice 2.pdf", "two");
    setup.write("invoice 3.txt", "three");
    setup.scan(&root);
    assert_eq!(count(), 2);

    let rename = |name: &str| {
        setup
            .engine
            .with(|index| index.rename_saved_search(id, name))
    };
    // Names differ by more than capitals.
    assert_eq!(rename("ALL").unwrap_err().code, ErrorCode::InvalidInput);
    rename("INVOICES THIS MONTH").unwrap();
    assert_eq!(list()[1].name, "INVOICES THIS MONTH");

    // Without its folder it must not search everywhere.
    setup
        .engine
        .with(|index| index.remove_root(root.id))
        .unwrap();
    assert!(list()[1].folder_gone && !list()[0].folder_gone);
    assert_eq!(list()[1].search.root_id, None);

    setup
        .engine
        .with(|index| index.delete_saved_search(id))
        .unwrap();
    assert_eq!(list().len(), 1);
    assert_eq!(rename("x").unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn choices_that_make_no_sense_are_not_saved() {
    let setup = Setup::new();
    let refuse = |name: &str, search: SavedChoices| {
        setup
            .engine
            .with(|index| index.save_search(name, &search))
            .unwrap_err()
            .code
    };
    let ok = SavedChoices::default;
    assert_eq!(refuse(" ", ok()), ErrorCode::InvalidInput);
    assert_eq!(refuse(&"n".repeat(81), ok()), ErrorCode::InvalidInput);
    assert_eq!(refuse("folder", invoices(Some(77))), ErrorCode::NotFound);
    for wrong in [
        SavedChoices {
            text: "x".repeat(300),
            ..ok()
        },
        SavedChoices {
            min_size: Some(5),
            max_size: Some(4),
            ..ok()
        },
        SavedChoices {
            file_type: Some("PDF or 1=1".into()),
            ..ok()
        },
        SavedChoices {
            period: Some(Period::Week),
            modified_after_ms: Some(1),
            ..ok()
        },
    ] {
        assert_eq!(refuse("wrong", wrong), ErrorCode::InvalidInput);
    }
}
