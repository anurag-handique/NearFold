mod common;

use common::*;
use neofile_core::{ErrorCode, SearchQuery, Sort};
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

fn scanned(files: &[&str]) -> Setup {
    let setup = Setup::new();
    for name in files {
        setup.write(name, name);
    }
    setup.scan(&setup.add());
    setup
}

#[test]
fn partial_names_are_found_including_one_and_two_letters() {
    let setup = scanned(&[
        "Invoice-2025.pdf",
        "notes.txt",
        "Résumé.docx",
        "z.md",
        "हिन्दी.txt",
    ]);
    assert_eq!(setup.names("voice"), ["Invoice-2025.pdf"]);
    assert_eq!(setup.names("INV"), ["Invoice-2025.pdf"]);
    assert_eq!(setup.names("20"), ["Invoice-2025.pdf"]);
    assert_eq!(setup.names("z"), ["z.md"]);
    assert_eq!(setup.names("resume"), ["Résumé.docx"]);
    assert_eq!(setup.names("É"), ["Résumé.docx"]);
    assert_eq!(setup.names("हि"), ["हिन्दी.txt"]);
    assert_eq!(setup.names("हिन्दी"), ["हिन्दी.txt"]);
    assert_eq!(setup.names("2025 inv"), ["Invoice-2025.pdf"]);
    assert_eq!(setup.names("invoice notes"), [""; 0]);
    assert_eq!(setup.names("   ").len(), 5);
}

#[test]
fn folders_in_the_path_are_searched_too() {
    let setup = scanned(&["Taxes/2024/letter.txt", "Taxes/other.txt", "letter.txt"]);
    assert_eq!(setup.names("taxes"), ["letter.txt", "other.txt"]);
    assert_eq!(setup.names("taxes letter"), ["letter.txt"]);
    assert_eq!(setup.names("24"), ["letter.txt"]);
    let typed = format!("taxes{}20", std::path::MAIN_SEPARATOR);
    assert_eq!(setup.names(&typed), ["letter.txt"]);
}

#[test]
fn typed_symbols_are_only_text() {
    let names = [
        "100%_done.txt",
        "it's; DROP TABLE files;--.txt",
        "plain.txt",
        "a(b)*c.md",
    ];
    let names: Vec<&str> = names
        .into_iter()
        .filter(|name| !cfg!(windows) || !name.contains('*'))
        .collect();
    let setup = scanned(&names);
    assert_eq!(setup.names("%"), ["100%_done.txt"]);
    assert_eq!(setup.names("0%_"), ["100%_done.txt"]);
    assert_eq!(setup.names("_"), ["100%_done.txt"]);
    assert_eq!(setup.names("'s;"), ["it's; DROP TABLE files;--.txt"]);
    for text in [
        "\"",
        "\"\"\"",
        "plain OR done",
        "name:plain",
        "NEAR(a b)",
        "pla*",
    ] {
        assert!(setup.find(text).is_empty(), "{text:?}");
    }
    // Only Linux allows a star in a name.
    let starred: &[&str] = if cfg!(windows) { &[] } else { &["a(b)*c.md"] };
    assert_eq!(setup.names("*"), starred);
    assert_eq!(setup.find("").len(), names.len());
}

#[test]
fn filters_combine_with_each_other_and_with_text() {
    let setup = Setup::new();
    let other = setup.temp.path().join("other");
    fs::create_dir(&other).unwrap();
    let make = |path: std::path::PathBuf, size: usize, day: u64| {
        fs::write(&path, vec![b'x'; size]).unwrap();
        let time = UNIX_EPOCH + Duration::from_secs(day * 86_400);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    };
    make(setup.files.join("report old.pdf"), 100, 10);
    make(setup.files.join("report new.pdf"), 100, 20);
    make(setup.files.join("report new.TXT"), 100, 20);
    make(setup.files.join("report big.pdf"), 9000, 20);
    make(setup.files.join("letter.pdf"), 100, 20);
    make(other.join("report new.pdf"), 100, 20);
    let first = setup.add();
    let second = setup.engine.with(|index| index.add_root(&other)).unwrap();
    setup.scan(&first);
    setup.scan(&second);

    let day = |day: i64| Some(day * 86_400_000);
    let all = SearchQuery {
        text: "report".into(),
        root_id: Some(first.id),
        extensions: vec!["pdf".into()],
        max_size: Some(100),
        modified_after_ms: day(20),
        modified_before_ms: day(20),
        ..Default::default()
    };
    let count = |query: SearchQuery| find(&setup.engine, &query).len();
    let found = find(&setup.engine, &all);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "report new.pdf");
    assert_eq!(found[0].display_folder, display(&setup.files));

    // Taking away any one filter lets exactly one more file in.
    assert_eq!(
        count(SearchQuery {
            text: String::new(),
            ..all.clone()
        }),
        2
    );
    assert_eq!(
        count(SearchQuery {
            root_id: None,
            ..all.clone()
        }),
        2
    );
    assert_eq!(
        count(SearchQuery {
            extensions: vec![],
            ..all.clone()
        }),
        2
    );
    assert_eq!(
        count(SearchQuery {
            max_size: None,
            ..all.clone()
        }),
        2
    );
    assert_eq!(
        count(SearchQuery {
            modified_after_ms: None,
            ..all.clone()
        }),
        2
    );
    assert_eq!(
        count(SearchQuery {
            extensions: vec!["PDF".into(), "txt".into()],
            ..all
        }),
        2
    );
}

#[test]
fn sorting_and_pages_cover_everything_once() {
    let setup = Setup::with_corpus(700);
    setup.scan(&setup.add());
    for sort in [Sort::Relevance, Sort::Name, Sort::Size, Sort::Modified] {
        for descending in [false, true] {
            let query = SearchQuery {
                sort,
                descending,
                limit: Some(97),
                ..Default::default()
            };
            let rows = find(&setup.engine, &query);
            let mut ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), 700);
            let mut keys: Vec<i64> = rows
                .iter()
                .map(|row| match sort {
                    Sort::Size => row.size,
                    Sort::Modified => row.modified_ms.unwrap(),
                    _ => 0,
                })
                .collect();
            if descending {
                keys.reverse();
            }
            assert!(keys.is_sorted());
        }
    }
}

#[test]
fn the_best_match_comes_first() {
    let setup = scanned(&["my plan.txt", "plan/zebra.txt", "planner.txt", "plan.txt"]);
    let names: Vec<String> = setup.find("plan").into_iter().map(|row| row.name).collect();
    assert_eq!(
        names,
        ["plan.txt", "planner.txt", "my plan.txt", "zebra.txt"]
    );
}

#[test]
fn impossible_searches_are_refused() {
    let setup = Setup::new();
    let bad = [
        SearchQuery {
            text: "x".repeat(300),
            ..Default::default()
        },
        SearchQuery {
            text: "a ".repeat(20),
            ..Default::default()
        },
        SearchQuery {
            min_size: Some(-1),
            ..Default::default()
        },
        SearchQuery {
            min_size: Some(9),
            max_size: Some(1),
            ..Default::default()
        },
        SearchQuery {
            modified_after_ms: Some(9),
            modified_before_ms: Some(1),
            ..Default::default()
        },
        SearchQuery {
            extensions: vec!["".into()],
            ..Default::default()
        },
        SearchQuery {
            extensions: vec!["x".into(); 101],
            ..Default::default()
        },
        SearchQuery {
            cursor: Some("1; DROP TABLE files".into()),
            ..Default::default()
        },
    ];
    for query in bad {
        let error = setup
            .engine
            .with(|index| index.search_files(&query))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{query:?}");
    }
    // Extreme but valid numbers must not overflow.
    let query = SearchQuery {
        modified_after_ms: Some(i64::MIN),
        modified_before_ms: Some(i64::MAX),
        ..Default::default()
    };
    assert!(find(&setup.engine, &query).is_empty());
}

#[test]
fn files_on_a_missing_drive_can_be_left_out() {
    let setup = scanned(&["away.txt"]);
    let here = setup.temp.path().join("here");
    std::fs::create_dir(&here).unwrap();
    std::fs::write(here.join("here.txt"), "x").unwrap();
    let root = setup.engine.with(|index| index.add_root(&here)).unwrap();
    setup.scan(&root);
    let include = |value| {
        setup
            .engine
            .with(|index| index.set_setting("search.includeOffline", value))
            .unwrap();
    };
    include("off");
    assert_eq!(setup.names(""), ["away.txt", "here.txt"]);

    std::fs::rename(&setup.files, setup.temp.path().join("unplugged")).unwrap();
    let roots = setup.engine.with(|index| index.list_roots()).unwrap();
    let gone = roots.iter().find(|other| other.id != root.id).unwrap();
    setup.scan(gone);
    for text in ["", "txt", "ay"] {
        assert!(!setup.names(text).contains(&"away.txt".into()), "{text}");
    }
    include("on");
    assert_eq!(setup.names(""), ["away.txt", "here.txt"]);
    assert!(setup.find("away")[0].missing);
}

#[test]
fn short_words_give_the_same_first_page_as_the_general_search() {
    let setup = Setup::with_corpus(3000);
    for name in [
        "in.txt",
        "IN",
        "in.",
        "in.in.txt",
        "@.txt",
        "in dir/zz.txt",
        "b_in.txt",
        "Éin.txt",
    ] {
        if name != "in." || cfg!(unix) {
            setup.write(name, name);
        }
    }
    let root = setup.add();
    setup.scan(&root);
    for text in [
        "e", "in", "IN", " z ", "zz", "q9", "@", "_", ".", "0", "/", "é", "a.", "%",
    ] {
        for limit in [1, 7, 100, 500] {
            let quick = SearchQuery {
                text: text.into(),
                limit: Some(limit),
                ..Default::default()
            };
            // A filter that leaves nothing out takes the general way.
            let general = SearchQuery {
                min_size: Some(0),
                ..quick.clone()
            };
            let ask = |query| {
                setup
                    .engine
                    .with(|index| index.search_files(query))
                    .unwrap()
            };
            assert_eq!(ask(&quick), ask(&general), "{text} {limit}");
        }
    }
}

#[test]
fn words_in_the_name_come_before_words_in_the_folder() {
    let setup = scanned(&[
        "budget/report/a photo.jpg",
        "work/report on the new budget.txt",
        "work/annual_budget_report.txt",
        "work/Budget Report 2024.txt",
        "work/budget-report.txt",
        "budget/b report.txt",
    ]);
    let names = |text: &str| -> Vec<String> {
        let rows = setup.find(text);
        rows.into_iter().map(|row| row.name).collect()
    };
    assert_eq!(
        names("budget report"),
        [
            "budget-report.txt",
            "Budget Report 2024.txt",
            "annual_budget_report.txt",
            "report on the new budget.txt",
            "b report.txt",
            "a photo.jpg",
        ]
    );
}

#[test]
fn the_beginning_of_a_word_comes_before_its_middle() {
    let setup = scanned(&[
        "airplane.txt",
        "HousePlan.txt",
        "old plan.txt",
        "x/Résumé.txt",
    ]);
    let names: Vec<String> = setup.find("plan").into_iter().map(|row| row.name).collect();
    assert_eq!(names, ["HousePlan.txt", "old plan.txt", "airplane.txt"]);
    assert_eq!(setup.names("resume"), ["Résumé.txt"]);
}

#[test]
fn a_path_finds_its_file_and_no_other() {
    let setup = scanned(&[
        "app/main.rs",
        "tool/main.rs",
        "my app/src/main.rs",
        "app/domain.rs",
        "app/main.rs.bak",
    ]);
    let folders = |text: &str| -> Vec<(String, String)> {
        let rows = setup.find(text);
        let end = |folder: &str| folder.rsplit(['/', '\\']).next().unwrap().to_owned();
        rows.into_iter()
            .map(|row| (end(&row.display_folder), row.name))
            .collect()
    };
    let own = |folder: &str, name: &str| (folder.to_owned(), name.to_owned());
    for text in ["app/main.rs", "APP\\Main.rs"] {
        assert_eq!(
            folders(text),
            [own("app", "main.rs"), own("app", "main.rs.bak")]
        );
    }
    // Pasted whole, with a space in it, as the file manager gives it.
    // The folder for tests can have a short name in Windows (RUNNER~1), which the file manager never shows.
    let files = fs::canonicalize(&setup.files).unwrap();
    let files = files.display().to_string();
    let files = std::path::Path::new(files.trim_start_matches(r"\\?\"));
    let whole = files.join("my app").join("src").join("main.rs");
    assert_eq!(
        folders(&whole.display().to_string()),
        [own("src", "main.rs")]
    );
    assert_eq!(
        folders(&format!("\"{}\"", whole.display())),
        [own("src", "main.rs")]
    );
    assert!(folders("other/main.rs").is_empty());
}

#[test]
fn small_and_large_letters_and_whole_words_count_when_asked() {
    let setup = scanned(&[
        "Art.png",
        "art_2.png",
        "party.txt",
        "start/plan.txt",
        "Art/plan b.txt",
    ]);
    let names = |text: &str, match_case, whole_words| {
        let query = SearchQuery {
            text: text.into(),
            match_case,
            whole_words,
            ..Default::default()
        };
        let mut names: Vec<_> = find(&setup.engine, &query)
            .into_iter()
            .map(|row| row.name)
            .collect();
        names.sort();
        names
    };
    assert_eq!(names("art", false, false).len(), 5);
    assert_eq!(
        names("art", false, true),
        ["Art.png", "art_2.png", "plan b.txt"]
    );
    assert_eq!(names("Art", true, false), ["Art.png", "plan b.txt"]);
    assert_eq!(names("art", true, true), ["art_2.png"]);
    // One and two letters take another way.
    assert_eq!(names("b", false, true), ["plan b.txt"]);
    assert_eq!(names("A", true, false), ["Art.png", "plan b.txt"]);
}

#[test]
fn groups_stay_together_over_all_pages() {
    use neofile_core::GroupBy;
    let setup = scanned(&["b/1.txt", "a/2.pdf", "b/3.pdf", "a/4.txt", "a/5.pdf"]);
    let old = setup.write("b/0.txt", "old");
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(900 * 86_400))
        .unwrap();
    let root = setup.engine.with(|index| index.list_roots()).unwrap()[0].clone();
    setup.scan(&root);
    let order = |group, limit| {
        let mut query = SearchQuery {
            group,
            limit: Some(limit),
            ..Default::default()
        };
        let mut names = Vec::new();
        loop {
            let page = setup
                .engine
                .with(|index| index.search_files(&query))
                .unwrap();
            names.extend(page.items.into_iter().map(|row| row.name));
            query.cursor = page.next_cursor;
            if query.cursor.is_none() {
                return names.concat().replace(".pdf", "p").replace(".txt", "t");
            }
        }
    };
    for limit in [2, 100] {
        assert_eq!(order(GroupBy::None, limit), "0t1t2p3p4t5p");
        assert_eq!(order(GroupBy::Type, limit), "2p3p5p0t1t4t");
        assert_eq!(order(GroupBy::Folder, limit), "2p4t5p0t1t3p");
        assert_eq!(order(GroupBy::Date, limit), "1t2p3p4t5p0t");
    }
}
