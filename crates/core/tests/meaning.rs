mod common;

use common::*;
use neofile_core::{
    CANCELLED, DocumentReader, Engine, ErrorCode, JobKind, JobState, MeaningModel, NOT_AVAILABLE,
    Parts, Passage, Place, PlaceKind, ScanJob, SearchQuery, SystemFolders, TOO_LONG, Within,
};
use rusqlite::Connection;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Every line of a .txt file is a passage; in a .doc file each is a page.
struct Lines;

impl DocumentReader for Lines {
    fn version(&self, _name: &str) -> i64 {
        1
    }

    fn reads(&self, name: &str) -> bool {
        name.ends_with(".txt") || name.ends_with(".doc")
    }

    fn read(
        &self,
        mut file: &File,
        name: &str,
        _languages: &[String],
        _cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> Result<bool, &'static str> {
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|_| "unreadable")?;
        for (at, line) in text.lines().enumerate() {
            sink(Passage {
                place: Place {
                    kind: if name.ends_with(".doc") {
                        PlaceKind::Page
                    } else {
                        PlaceKind::Lines
                    },
                    number: Some(at as i64 + 1),
                    label: None,
                    confidence: None,
                    inside: None,
                },
                text: line.to_owned(),
            });
        }
        Ok(true)
    }
}

/// Knows three meanings: animals, money and weather. Reads at most 1,200 bytes.
struct Three {
    name: Mutex<Option<String>>,
    read: AtomicUsize,
    seen: Mutex<Vec<String>>,
    /// Hangs until it is told to stop.
    slow: AtomicBool,
    broken: AtomicBool,
}

impl Three {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            name: Mutex::new(Some("three".into())),
            read: AtomicUsize::new(0),
            seen: Mutex::default(),
            slow: AtomicBool::new(false),
            broken: AtomicBool::new(false),
        })
    }

    fn vector(text: &str) -> Vec<f32> {
        let count = |words: &[&str]| words.iter().map(|word| text.matches(word).count()).sum();
        let numbers: [usize; 3] = [
            count(&["cat", "dog", "animal"]),
            count(&["rent", "price", "cost"]),
            count(&["rain", "sun", "forecast"]),
        ];
        let mut vector: Vec<f32> = numbers.iter().map(|&count| count as f32).collect();
        vector.push(if numbers == [0; 3] { 1.0 } else { 0.0 });
        vector
    }
}

impl MeaningModel for Three {
    fn name(&self) -> Option<String> {
        self.name.lock().unwrap().clone()
    }

    fn size(&self) -> usize {
        4
    }

    fn least(&self) -> f32 {
        0.5
    }

    fn read(&self, texts: &[String], cancel: &AtomicBool) -> Result<Vec<Vec<f32>>, &'static str> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(NOT_AVAILABLE);
        }
        while self.slow.load(Ordering::Relaxed) {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if texts.iter().any(|text| text.len() > 1200) {
            return Err(TOO_LONG);
        }
        self.read.fetch_add(texts.len(), Ordering::Relaxed);
        self.seen.lock().unwrap().extend(texts.iter().cloned());
        Ok(texts.iter().map(|text| Self::vector(text)).collect())
    }

    fn search(&self, text: &str, _cancel: &AtomicBool) -> Result<Vec<f32>, &'static str> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(NOT_AVAILABLE);
        }
        Ok(Self::vector(text))
    }
}

fn open_with(temp: &Path, model: Option<Arc<Three>>) -> Engine {
    let parts = Parts {
        reader: Some(Arc::new(Lines)),
        meaning: model.map(|model| model as Arc<dyn MeaningModel>),
        ..Parts::default()
    };
    Engine::open_with(&temp.join("data"), SystemFolders::default(), parts).unwrap()
}

fn reopen(setup: Setup, model: Option<Arc<Three>>) -> Setup {
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    Setup {
        engine: open_with(temp.path(), model),
        temp,
        files,
    }
}

fn setup() -> (Setup, Arc<Three>) {
    let model = Three::new();
    let setup = reopen(Setup::new(), Some(Arc::clone(&model)));
    setup.write("pets.txt", "a cat\na dog\n");
    setup.write("flat.txt", "the rent is due\n");
    setup.write("letter.txt", "hello there\n");
    (setup, model)
}

fn switch(setup: &Setup, value: &str) {
    setup
        .engine
        .with(|index| index.set_setting("search.meaning", value))
        .unwrap();
}

/// Waits until nothing waits or runs any more. Scans first if asked to.
fn settle(setup: &Setup, scan: bool) {
    let list = || {
        let page = setup.engine.with(|index| index.list_scan_jobs(None));
        page.unwrap().items
    };
    if scan {
        let roots = setup.engine.with(|index| index.list_roots()).unwrap();
        let root = roots.first().cloned().unwrap_or_else(|| setup.add());
        setup.scan(&root);
    }
    // The queue decides about the next job just after one has ended.
    let mut quiet = 0;
    while quiet < 25 {
        let busy = |job: &ScanJob| {
            matches!(
                job.state,
                JobState::Queued | JobState::Running | JobState::Paused
            )
        };
        quiet = if list().iter().any(busy) {
            0
        } else {
            quiet + 1
        };
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn query(text: &str) -> SearchQuery {
    SearchQuery {
        text: text.into(),
        ..SearchQuery::default()
    }
}

fn names(setup: &Setup, text: &str) -> Vec<String> {
    let page = setup.engine.search_meaning(&query(text)).unwrap();
    page.items.into_iter().map(|hit| hit.file.name).collect()
}

fn summary(setup: &Setup) -> (bool, bool, i64, i64) {
    let summary = setup.engine.with(|index| index.meaning_summary());
    let summary = summary.unwrap().unwrap();
    (summary.on, summary.model, summary.documents, summary.ready)
}

/// What is really stored: pieces that the model has read, and vectors.
fn stored(setup: &Setup) -> (i64, i64) {
    let index = Connection::open(setup.temp.path().join("data").join("index.db")).unwrap();
    let count = |table: &str| {
        index
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap_or(-1)
    };
    (
        count("pieces WHERE meaning = 1"),
        count("passage_vectors_rowids"),
    )
}

#[test]
fn nothing_happens_until_it_is_switched_on() {
    let (setup, model) = setup();
    settle(&setup, true);
    assert_eq!(model.read.load(Ordering::Relaxed), 0);
    assert_eq!(summary(&setup), (false, true, 3, 0));
    assert!(names(&setup, "animal").is_empty());
    assert_eq!(stored(&setup), (0, -1));
    let asked = setup.engine.with(|index| index.prepare_meaning());
    assert_eq!(asked.unwrap_err().code, ErrorCode::InvalidInput);

    // Without the programs for it, it is not offered at all, and the rest works.
    let setup = reopen(setup, None);
    assert_eq!(
        setup.engine.with(|index| index.meaning_summary()).unwrap(),
        None
    );
    let asked = setup.engine.search_meaning(&query("animal"));
    assert_eq!(asked.unwrap_err().code, ErrorCode::NotFound);
    settle(&setup, true);
    let found = setup.engine.with(|i| i.search_contents(&query("rent")));
    assert_eq!(found.unwrap().items.len(), 1);
}

#[test]
fn documents_are_found_by_what_they_mean() {
    let (setup, model) = setup();
    settle(&setup, true);
    switch(&setup, "on");
    settle(&setup, false);
    assert_eq!(summary(&setup), (true, true, 3, 3));
    assert_eq!(names(&setup, "animal"), ["pets.txt"]);
    assert_eq!(names(&setup, "price"), ["flat.txt"]);
    assert!(names(&setup, " ?! ").is_empty());
    // Short neighbours are read together, after the title of the document.
    let seen = model.seen.lock().unwrap().clone();
    assert!(seen.contains(&"a cat\na cat\na dog".to_owned()), "{seen:?}");
    let page = setup.engine.search_meaning(&query("animal")).unwrap();
    assert_eq!(page.items[0].place.number, Some(1));
    assert_eq!(page.items[0].snippet[0].text, "a cat a dog");
    assert!(!page.items[0].snippet[0].hit);

    // The same filters as for the other searches.
    let none = SearchQuery {
        extensions: vec!["pdf".into()],
        ..query("animal")
    };
    assert!(setup.engine.search_meaning(&none).unwrap().items.is_empty());

    // Only what is new or changed is read again.
    let before = model.read.load(Ordering::Relaxed);
    setup.write("flat.txt", "a dog moved in, and another dog\n");
    setup.write("sky.txt", "rain and more rain\n");
    settle(&setup, true);
    assert_eq!(model.read.load(Ordering::Relaxed), before + 2);
    assert!(names(&setup, "price").is_empty());
    assert_eq!(names(&setup, "forecast"), ["sky.txt"]);
    assert_eq!(names(&setup, "animal").len(), 2);

    fs::remove_file(setup.files.join("pets.txt")).unwrap();
    settle(&setup, true);
    settle(&setup, true);
    assert_eq!(names(&setup, "animal"), ["flat.txt"]);
    let (parts, vectors) = stored(&setup);
    assert_eq!(parts, vectors);
}

#[test]
fn switching_it_off_deletes_every_vector() {
    for key in ["search.meaning", "search.contents"] {
        let (setup, _) = setup();
        switch(&setup, "on");
        settle(&setup, true);
        assert_eq!(stored(&setup), (3, 3));
        setup
            .engine
            .with(|index| index.set_setting(key, "off"))
            .unwrap();
        assert_eq!(stored(&setup), (0, -1), "{key}");
        assert!(names(&setup, "animal").is_empty());
        setup
            .engine
            .with(|index| index.set_setting(key, "on"))
            .unwrap();
        settle(&setup, true);
        assert_eq!(names(&setup, "animal"), ["pets.txt"], "{key}");
    }
}

#[test]
fn removing_a_folder_deletes_its_vectors() {
    let (setup, _) = setup();
    switch(&setup, "on");
    settle(&setup, true);
    let root = setup.engine.with(|index| index.list_roots()).unwrap()[0].id;
    setup.engine.with(|index| index.remove_root(root)).unwrap();
    assert_eq!(stored(&setup), (0, 0));
}

#[test]
fn another_model_starts_afresh() {
    let (setup, model) = setup();
    switch(&setup, "on");
    settle(&setup, true);
    *model.name.lock().unwrap() = Some("other".into());
    // Vectors of two models must never be compared.
    assert_eq!(summary(&setup), (true, true, 3, 0));
    assert!(names(&setup, "animal").is_empty());
    settle(&setup, true);
    assert_eq!(summary(&setup), (true, true, 3, 3));
    assert_eq!(names(&setup, "animal"), ["pets.txt"]);
    assert_eq!(stored(&setup), (3, 3));
    // The file of the model is gone.
    *model.name.lock().unwrap() = None;
    settle(&setup, true);
    assert_eq!(summary(&setup), (true, false, 3, 0));
    assert!(names(&setup, "animal").is_empty());
}

#[test]
fn long_text_is_covered_to_its_end() {
    let (setup, model) = setup();
    let filler = "and so on, for a while. ".repeat(300);
    setup.write("long.doc", &format!("{filler}the forecast\n{filler}a cat"));
    // Too long for the model although it is short enough for us: many three-byte letters.
    setup.write("odd.doc", &format!("{} sun", "語".repeat(650)));
    // Nothing to understand in it.
    setup.write("empty.doc", "* * *\n");
    switch(&setup, "on");
    settle(&setup, true);
    let (_, _, documents, ready) = summary(&setup);
    assert_eq!((documents, ready), (6, 6));
    let page = setup.engine.search_meaning(&query("forecast")).unwrap();
    let hit = page
        .items
        .iter()
        .find(|hit| hit.file.name == "long.doc")
        .unwrap();
    assert_eq!(hit.place.number, Some(1));
    assert!(hit.snippet[0].text.contains("for a while"));
    assert!(names(&setup, "sun").contains(&"odd.doc".to_owned()));
    let (parts, vectors) = stored(&setup);
    assert_eq!(parts, vectors);
    let all = model.seen.lock().unwrap().concat();
    // All of it, and some sentences twice, where one piece goes on from another.
    assert!(all.matches("while.").count() >= 600);
}

#[test]
fn it_stops_when_asked_and_goes_on_later() {
    let (setup, model) = setup();
    settle(&setup, true);
    model.slow.store(true, Ordering::Relaxed);
    switch(&setup, "on");
    let find = || {
        let page = setup.engine.with(|index| index.list_scan_jobs(None));
        let jobs = page.unwrap().items;
        jobs.into_iter().find(|job| job.kind == JobKind::Meaning)
    };
    let job = find().unwrap();
    setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(find().unwrap().state, JobState::Paused);
    setup
        .engine
        .with(|index| index.resume_scan(job.id))
        .unwrap();
    setup
        .engine
        .with(|index| index.cancel_scan(job.id))
        .unwrap();
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Cancelled);
    assert_eq!(summary(&setup).3, 0);
    // Closing the app in the middle.
    setup.engine.with(|index| index.prepare_meaning()).unwrap();
    model.slow.store(false, Ordering::Relaxed);
    let setup = reopen(setup, Some(Arc::clone(&model)));
    settle(&setup, false);
    assert_eq!(summary(&setup), (true, true, 3, 3));
    assert_eq!(names(&setup, "animal"), ["pets.txt"]);
}

#[test]
fn a_model_that_does_not_start_leaves_the_other_searches_alone() {
    let (setup, model) = setup();
    model.broken.store(true, Ordering::Relaxed);
    switch(&setup, "on");
    settle(&setup, true);
    let jobs = setup.engine.with(|index| index.list_scan_jobs(None));
    let job = jobs.unwrap().items.remove(0);
    assert_eq!((job.kind, job.state), (JobKind::Meaning, JobState::Failed));
    let asked = setup.engine.search_meaning(&query("animal"));
    assert_eq!(asked.unwrap_err().code, ErrorCode::Unavailable);
    let found = setup.engine.with(|i| i.search_contents(&query("rent")));
    assert_eq!(found.unwrap().items.len(), 1);
}

#[test]
fn a_question_gets_text_by_words_and_by_meaning() {
    let (setup, _) = setup();
    setup.write(
        "notes.txt",
        "Garden notes\nthe price of seeds\nseeds need rain\n",
    );
    settle(&setup, true);
    let ask = |words: Option<&str>| {
        let go = AtomicBool::new(false);
        let found = setup.engine.text_for_question(
            "what does the dog cost",
            words,
            &Within::default(),
            10,
            &go,
        );
        let mut found: Vec<_> = found
            .unwrap()
            .into_iter()
            .map(|one| (one.file.name, one.title, one.text))
            .collect();
        found.sort();
        found
    };
    let own = |name: &str, title: &str, text: &str| (name.into(), title.into(), text.into());
    // With search by meaning switched off, words alone. Neighbours come together.
    let whole = "Garden notes\nthe price of seeds\nseeds need rain";
    assert_eq!(
        ask(Some("\"seeds\"")),
        [own("notes.txt", "Garden notes", whole)]
    );
    assert!(ask(None).is_empty());
    switch(&setup, "on");
    settle(&setup, false);
    // The same text is not given twice, and what words alone would miss is there.
    assert_eq!(
        ask(Some("\"seeds\"")),
        [
            own("flat.txt", "the rent is due", "the rent is due"),
            own("notes.txt", "Garden notes", whole),
            own("pets.txt", "a cat", "a cat\na dog"),
        ]
    );
}

#[test]
fn a_chosen_type_is_found_however_many_closer_texts_there_are() {
    let (setup, _) = setup();
    // More than one search gives, each closer than the one that is wanted.
    let many: String = (0..1100).map(|at| format!("a dog {at}\n")).collect();
    setup.write("many.doc", &many);
    setup.write("one.txt", "a dog and the rent\n");
    switch(&setup, "on");
    settle(&setup, true);
    let of_type = |extension: &str| {
        let query = SearchQuery {
            extensions: vec![extension.into()],
            ..query("dog")
        };
        let page = setup.engine.search_meaning(&query).unwrap();
        let names: Vec<String> = page.items.into_iter().map(|hit| hit.file.name).collect();
        names
    };
    assert_eq!(of_type("txt"), ["pets.txt", "one.txt"]);
    assert_eq!(of_type("doc").len(), 50);
    let found = setup.engine.text_for_question(
        "dog",
        Some("\"rent\""),
        &Within {
            extensions: vec!["txt".into()],
            ..Within::default()
        },
        10,
        &AtomicBool::new(false),
    );
    // How close each one is, and 0 for what was compared and is too far away.
    let mut similar: Vec<(String, f32)> = found
        .unwrap()
        .into_iter()
        .map(|one| (one.file.name, one.similarity.unwrap()))
        .collect();
    similar.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(similar[0], ("flat.txt".into(), 0.0));
    assert!((similar[1].1 - 0.707).abs() < 0.01 && similar[1].0 == "one.txt");
    assert!((similar[2].1 - 1.0).abs() < 0.01 && similar[2].0 == "pets.txt");
}

#[test]
fn a_text_that_several_files_have_is_listed_once() {
    let (setup, _) = setup();
    setup.write("copy/pets.txt", "a cat\na dog\n");
    switch(&setup, "on");
    settle(&setup, true);
    assert_eq!(names(&setup, "cat"), ["pets.txt"]);
}
