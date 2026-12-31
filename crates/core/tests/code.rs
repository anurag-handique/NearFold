//! Projects, definitions and comments of made-up code folders. Nothing in them is ever run.

mod common;

use common::*;
use nearfold_core::{
    CodeHit, CodeSearch, DocumentReader, Engine, JobKind, JobState, Parts, Passage, Place,
    PlaceKind, SystemFolders, TextOf,
};
use std::fs::File;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Hands over lines in pieces and leaves blank ones out between them, as the real reader does.
struct Lines;

impl DocumentReader for Lines {
    fn version(&self, _: &str) -> i64 {
        1
    }

    fn reads(&self, name: &str) -> bool {
        !name.ends_with(".bin")
    }

    fn read(
        &self,
        mut file: &File,
        _: &str,
        _: &[String],
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> Result<bool, &'static str> {
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|_| "not_text")?;
        let lines: Vec<&str> = text.lines().collect();
        for (at, piece) in lines.chunks(3).enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled");
            }
            let blank = piece
                .iter()
                .take_while(|line| line.trim().is_empty())
                .count();
            sink(Passage {
                place: Place {
                    kind: PlaceKind::Lines,
                    number: Some((at * 3 + blank) as i64 + 1),
                    label: None,
                    confidence: None,
                    inside: None,
                },
                text: piece[blank..].join("\n").trim_end().to_owned(),
            });
        }
        Ok(true)
    }
}

fn setup(files: &[(&str, &str)]) -> Setup {
    let Setup {
        engine,
        temp,
        files: folder,
    } = Setup::new();
    drop(engine);
    let parts = Parts {
        reader: Some(Arc::new(Lines)),
        ..Parts::default()
    };
    let engine =
        Engine::open_with(&temp.path().join("data"), SystemFolders::default(), parts).unwrap();
    let setup = Setup {
        engine,
        temp,
        files: folder,
    };
    for (name, text) in files {
        setup.write(name, text);
    }
    setup
        .engine
        .with(|index| index.set_setting("scan.skipHidden", "off"))
        .unwrap();
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    read(&setup);
    setup
}

/// Waits until the text was read and looked through. The queue starts that job just after the scan has ended.
fn read(setup: &Setup) {
    let started = Instant::now();
    loop {
        let jobs = setup
            .engine
            .with(|index| index.list_scan_jobs(None))
            .unwrap()
            .items;
        let last = |kind| {
            jobs.iter()
                .filter(|job| job.kind == kind)
                .max_by_key(|job| job.id)
        };
        if let (Some(scan), Some(texts)) = (last(JobKind::Scan), last(JobKind::Texts))
            && texts.id > scan.id
            && texts.state == JobState::Completed
        {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(100));
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn find(setup: &Setup, text: &str, what: CodeSearch, project: Option<i64>) -> Vec<CodeHit> {
    setup
        .engine
        .search_code(text, what, project, None)
        .unwrap()
        .items
}

fn names(hits: &[CodeHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.text.as_str()).collect()
}

const CONFIG_RS: &str = "//! Reads the settings of the lamp.\n\n\n\n\n\n/// How bright the lamp may be.\npub struct LampConfig {\n    level: u8,\n}\n\nimpl LampConfig {\n    pub fn load() -> Self { todo!() }\n}\n";

fn projects() -> Setup {
    setup(&[
        ("lamp/Cargo.toml", "[package]\nname = \"lamp\"\n"),
        ("lamp/Cargo.lock", "version = 4\n"),
        ("lamp/README.md", "# Lamp\nSwitches a lamp on.\n"),
        ("lamp/.env.example", "PASSWORD=not-for-a-model\n"),
        ("lamp/src/config.rs", CONFIG_RS),
        ("lamp/target/debug/made.rs", "pub struct LampConfigMade;\n"),
        ("web/package.json", "{}\n"),
        (
            "web/src/lamp.ts",
            "// Draws the lamp\nexport function drawLampConfig() {}\n",
        ),
        (
            "web/node_modules/other/index.js",
            "function lampConfigOther() {}\n",
        ),
        ("notes.txt", "LampConfig is only named here\n"),
    ])
}

#[test]
fn projects_are_found_with_their_files_and_settings() {
    let setup = projects();
    let map = setup.engine.code_map().unwrap();
    let shown: Vec<_> = map
        .projects
        .iter()
        .map(|one| {
            (
                one.name.as_str(),
                one.made_for[0],
                one.files,
                one.code_files,
                one.configs,
            )
        })
        .collect();
    assert_eq!(shown, [("lamp", "rust", 5, 1, 3), ("web", "node", 2, 1, 1)]);
    assert_eq!((map.waiting, map.cut), (0, false));

    let configs = setup
        .engine
        .code_configs(Some(map.projects[0].folder_id))
        .unwrap();
    let mut configs: Vec<_> = configs
        .iter()
        .map(|one| (one.file.name.as_str(), one.what))
        .collect();
    configs.sort_unstable();
    assert_eq!(
        configs,
        [
            (".env.example", "environment"),
            ("Cargo.lock", "lock"),
            ("Cargo.toml", "package")
        ]
    );
    assert_eq!(setup.engine.code_configs(None).unwrap().len(), 4);
    assert!(setup.engine.code_configs(Some(999_999)).is_err());
}

#[test]
fn definitions_and_comments_are_found_at_their_line() {
    let setup = projects();
    let hits = find(&setup, "lampconfig", CodeSearch::Definitions, None);
    // The exact name first, and nothing from installed packages, build results or plain text.
    assert_eq!(names(&hits), ["LampConfig", "drawLampConfig"]);
    assert_eq!((hits[0].what.as_str(), hits[0].line), ("struct", 8));
    let load = &find(&setup, "load", CodeSearch::Definitions, None)[0];
    assert_eq!(
        (load.line, load.inside.as_deref()),
        (13, Some("LampConfig"))
    );
    assert_eq!(find(&setup, "lo", CodeSearch::Definitions, None).len(), 1);

    let hits = find(&setup, "bright lamp", CodeSearch::Comments, None);
    assert_eq!((hits.len(), hits[0].line), (1, 7));
    // A word that is only in the code itself is no comment.
    assert!(find(&setup, "level", CodeSearch::Comments, None).is_empty());

    let web = setup.engine.code_map().unwrap().projects[1].folder_id;
    let hits = find(&setup, "lamp", CodeSearch::Definitions, Some(web));
    assert_eq!(names(&hits), ["drawLampConfig"]);
    for odd in [
        "",
        "  ",
        "\"",
        "\" OR 1",
        "*",
        "a\u{0}b",
        "'; DROP TABLE files",
        "%",
    ] {
        for what in [CodeSearch::Definitions, CodeSearch::Comments] {
            assert!(find(&setup, odd, what, None).is_empty(), "{odd:?}");
        }
    }
    let far = setup
        .engine
        .search_code("lamp", CodeSearch::Definitions, None, Some("x"));
    assert!(far.is_err());
}

#[test]
fn an_explanation_never_gets_passwords_packages_or_lists_of_versions() {
    let setup = projects();
    let map = setup.engine.code_map().unwrap();
    let of = TextOf::Code(map.projects[0].folder_id);
    let (text, more) = setup.engine.read_for_summary(&of).unwrap();
    let mut files: Vec<_> = text.iter().map(|one| one.file.name.as_str()).collect();
    files.dedup();
    assert_eq!(files, ["README.md", "Cargo.toml", "config.rs"]);
    assert!(!more);

    let plain = self::setup(&[("letters/a.txt", "no code")]);
    let folder = plain.engine.folders_named(&["letters".into()], 5).unwrap();
    let folder = folder.iter().find(|one| one.1 == "letters").unwrap().0;
    assert!(
        plain
            .engine
            .read_for_summary(&TextOf::Code(folder))
            .is_err()
    );
}

#[test]
fn a_changed_file_and_text_switched_off_leave_nothing_behind() {
    let setup = projects();
    setup.write(
        "web/src/lamp.ts",
        "export class Torch { shine() {} }\n// longer than before, so that it is read again\n",
    );
    let root = setup
        .engine
        .with(|index| index.list_roots())
        .unwrap()
        .remove(0);
    setup.scan(&root);
    read(&setup);
    let hits = find(&setup, "drawlamp", CodeSearch::Definitions, None);
    assert!(hits.is_empty());
    assert_eq!(
        names(&find(&setup, "torch", CodeSearch::Definitions, None)),
        ["Torch"]
    );
    setup
        .engine
        .with(|index| index.set_setting("search.contents", "off"))
        .unwrap();
    assert!(find(&setup, "torch", CodeSearch::Definitions, None).is_empty());
    let raw = rusqlite::Connection::open(setup.temp.path().join("data/index.db")).unwrap();
    for table in ["code_outlines", "code_definitions", "code_comments"] {
        let left: i64 = raw
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    raw.execute_batch(
        "INSERT INTO code_definitions_fts(code_definitions_fts) VALUES ('integrity-check')",
    )
    .unwrap();
}

#[test]
fn an_index_from_before_is_filled_from_its_own_text() {
    let setup = projects();
    let raw = rusqlite::Connection::open(setup.temp.path().join("data/index.db")).unwrap();
    raw.pragma_update(None, "foreign_keys", true).unwrap();
    raw.execute("DELETE FROM code_outlines", []).unwrap();
    drop(raw);
    assert!(setup.engine.code_map().unwrap().waiting > 0);
    assert!(find(&setup, "lampconfig", CodeSearch::Definitions, None).is_empty());
    let root = setup
        .engine
        .with(|index| index.list_roots())
        .unwrap()
        .remove(0);
    setup.scan(&root);
    read(&setup);
    assert_eq!(setup.engine.code_map().unwrap().waiting, 0);
    assert_eq!(
        find(&setup, "lampconfig", CodeSearch::Definitions, None).len(),
        2
    );
}

#[test]
fn broken_and_very_large_code_costs_only_itself() {
    let open = "/* never closed\nfn lost() {}\n".to_owned();
    let deep = format!("fn deep() {{ {} }}\n", "(".repeat(200_000));
    let many: String = (0..30_000).map(|at| format!("fn f{at}() {{}}\n")).collect();
    let line = format!(
        "const LONG: &str = \"{}\";\nfn after() {{}}\n",
        "x".repeat(3 << 20)
    );
    let setup = setup(&[
        ("a/Cargo.toml", ""),
        ("a/open.rs", &open),
        ("a/deep.rs", &deep),
        ("a/many.rs", &many),
        ("a/line.rs", &line),
        ("a/film.ts", "G@\u{1}\u{2}"),
        ("a/good.rs", "fn healthy() {}\n"),
    ]);
    assert_eq!(
        names(&find(&setup, "healthy", CodeSearch::Definitions, None)),
        ["healthy"]
    );
    assert_eq!(setup.engine.code_map().unwrap().waiting, 0);
    let after = &find(&setup, "after", CodeSearch::Definitions, None)[0];
    assert_eq!(after.line, 2);
}

#[test]
fn many_files_stay_quick() {
    let texts: Vec<(String, String)> = (0..3000)
        .map(|at| {
            let text: String = (0..20)
                .map(|n| format!("/// Part {n} of file {at}\npub fn part_{at}_{n}() {{}}\n"))
                .collect();
            (format!("p{}/src/file{at}.rs", at % 30), text)
        })
        .collect();
    let mut files: Vec<(&str, &str)> = texts
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let tomls: Vec<String> = (0..30).map(|at| format!("p{at}/Cargo.toml")).collect();
    files.extend(tomls.iter().map(|name| (name.as_str(), "[package]\n")));
    let setup = self::setup(&files);
    let started = Instant::now();
    assert_eq!(setup.engine.code_map().unwrap().projects.len(), 30);
    let map = started.elapsed();
    let started = Instant::now();
    // In all 60,000 names.
    let page = setup
        .engine
        .search_code("part", CodeSearch::Definitions, None, None)
        .unwrap();
    let widest = started.elapsed();
    let started = Instant::now();
    assert_eq!(
        names(&find(&setup, "part_17_3", CodeSearch::Definitions, None)),
        ["part_17_3"]
    );
    println!(
        "map {map:?}, 60,000 hits {widest:?}, one hit {:?}",
        started.elapsed()
    );
    assert_eq!(
        (page.items.len(), page.next_cursor.as_deref()),
        (50, Some("50"))
    );
    assert!(map < Duration::from_secs(3) && widest < Duration::from_secs(3));
}
