mod common;

use common::*;
use neofile_core::{
    ContentHit, DocumentReader, Engine, ErrorCode, JobKind, JobState, NOT_AVAILABLE, Parts,
    Passage, Place, PlaceKind, ScanJob, SearchQuery, SortBy, Surroundings, SystemFolders, TextPart,
    Within,
};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Stands in for the program that reads documents. Every paragraph of a .doc file here is a "page".
#[derive(Default)]
struct Simple {
    version: i64,
    /// The version for files whose name starts with "song".
    songs: i64,
    documents: AtomicUsize,
    /// Reading hangs until it is told to stop.
    slow: AtomicBool,
    missing: bool,
    scans: AtomicUsize,
    /// In bytes; 0 for none.
    memory: AtomicU64,
}

impl DocumentReader for Simple {
    fn version(&self, name: &str) -> i64 {
        if name.starts_with("song") {
            self.songs
        } else {
            self.version
        }
    }

    fn reads(&self, name: &str) -> bool {
        name.ends_with(".doc") || name.ends_with(".txt")
    }

    fn reads_scans(&self) -> bool {
        true
    }

    fn is_recording(&self, name: &str) -> bool {
        name.starts_with("song")
    }

    fn limit_memory(&self, bytes: Option<u64>) {
        self.memory.store(bytes.unwrap_or(0), Ordering::Relaxed);
    }

    fn reads_picture(&self, name: &str) -> bool {
        name.ends_with(".jpg")
    }

    fn read(
        &self,
        mut file: &File,
        name: &str,
        languages: &[String],
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> Result<bool, &'static str> {
        if self.missing {
            return Err(NOT_AVAILABLE);
        }
        self.documents.fetch_add(1, Ordering::Relaxed);
        // A scanned document that hands over page after page.
        while name.starts_with("book") && self.slow.load(Ordering::Relaxed) {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled");
            }
            let mut page = passage(PlaceKind::Page, 1, "half a book");
            page.place.confidence = Some(80.0);
            sink(page);
            std::thread::sleep(Duration::from_millis(2));
        }
        while self.slow.load(Ordering::Relaxed) {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|_| "unreadable")?;
        // Needs 400 MB, and reads half of it with less when it is a "HALF" one.
        let memory = self.memory.load(Ordering::Relaxed);
        if text.starts_with("LARGE") && memory != 0 && memory < 400 << 20 {
            return Err("crashed");
        }
        if text.starts_with("HALF") && memory != 0 && memory < 400 << 20 {
            sink(passage(PlaceKind::Page, 1, "half"));
            return Ok(false);
        }
        if text.starts_with("LOCKED") {
            sink(passage(PlaceKind::Page, 1, "half of it"));
            return Err("password_protected");
        }
        if text.starts_with("SCAN") {
            self.scans.fetch_add(1, Ordering::Relaxed);
            for language in languages {
                let mut page = passage(PlaceKind::Page, 1, &format!("{language} {text}"));
                page.place.confidence = Some(80.0);
                sink(page);
            }
            return Ok(!languages.is_empty());
        }
        if name.ends_with(".txt") {
            sink(passage(PlaceKind::Lines, 1, &text));
        } else {
            for (at, page) in text.split("\n\n").enumerate() {
                sink(passage(PlaceKind::Page, at as i64 + 1, page));
            }
        }
        Ok(!text.contains("CUT"))
    }
}

fn passage(kind: PlaceKind, number: i64, text: &str) -> Passage {
    Passage {
        place: Place {
            kind,
            number: Some(number),
            label: None,
            confidence: None,
            inside: None,
        },
        text: text.to_owned(),
    }
}

fn open_with(temp: &Path, reader: Option<Arc<Simple>>) -> Engine {
    let parts = Parts {
        reader: reader.map(|reader| reader as Arc<dyn DocumentReader>),
        ..Parts::default()
    };
    Engine::open_with(&temp.join("data"), SystemFolders::default(), parts).unwrap()
}

fn setup() -> (Setup, Arc<Simple>) {
    let setup = Setup::new();
    let reader = Arc::new(Simple::default());
    (reopen(setup, Some(Arc::clone(&reader))), reader)
}

fn reopen(setup: Setup, reader: Option<Arc<Simple>>) -> Setup {
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    Setup {
        engine: open_with(temp.path(), reader),
        temp,
        files,
    }
}

/// Scans, then waits for the documents that are read after it.
fn update(setup: &Setup) -> Option<ScanJob> {
    let root = setup
        .engine
        .with(|index| index.list_roots())
        .unwrap()
        .pop()
        .unwrap_or_else(|| setup.add());
    let scan = setup.scan(&root);
    let jobs = || {
        setup
            .engine
            .with(|index| index.list_scan_jobs(None))
            .unwrap()
    };
    // The queue decides about the next job just after the scan has ended.
    for _ in 0..200 {
        let next = jobs()
            .items
            .into_iter()
            .find(|job| job.kind == JobKind::Texts && job.id > scan.id);
        if let Some(job) = next {
            return Some(wait(&setup.engine, job.id));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

fn hits(setup: &Setup, text: &str) -> Vec<ContentHit> {
    let query = SearchQuery {
        text: text.into(),
        ..Default::default()
    };
    let page = setup.engine.with(|index| index.search_contents(&query));
    page.unwrap().items
}

fn places(setup: &Setup, text: &str) -> Vec<(String, Option<i64>)> {
    let mut places: Vec<_> = hits(setup, text)
        .into_iter()
        .map(|hit| (hit.file.name, hit.place.number))
        .collect();
    places.sort();
    places
}

fn plain(parts: &[TextPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

fn index_holds(setup: &Setup, word: &str) -> bool {
    // Closing puts everything into the one file.
    let data = setup.temp.path().join("data");
    ["index.db", "index.db-wal"].iter().any(|name| {
        fs::read(data.join(name)).is_ok_and(|bytes| {
            bytes
                .windows(word.len())
                .any(|part| part.eq_ignore_ascii_case(word.as_bytes()))
        })
    })
}

#[test]
fn a_phrase_finds_the_file_the_page_and_the_words_around_it() {
    let (setup, _) = setup();
    setup.write(
        "lease.doc",
        "The first page.\n\nThis lease shall renew on 1 April\nfor a further term.\n\nLast page, April.",
    );
    setup.write("notes.txt", "one\ntwo\nApril is on the third line\n");
    setup.write("picture.png", "shall renew on");
    let before = snapshot(&setup.files);
    let job = update(&setup).unwrap();
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
    assert_eq!((job.files_seen, job.root_id), (2, 0));

    let found = hits(&setup, "\"renew on 1 april\"");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].place.kind, PlaceKind::Page);
    assert_eq!(
        (found[0].file.name.as_str(), found[0].place.number),
        ("lease.doc", Some(2))
    );
    assert_eq!(
        plain(&found[0].snippet),
        "This lease shall renew on 1 April for a further term."
    );
    let marked: Vec<_> = found[0].snippet.iter().filter(|part| part.hit).collect();
    assert_eq!(marked[0].text, "renew on 1 April");

    // Every place counts, and a line of text is named exactly.
    let april = [("lease.doc", 2), ("lease.doc", 3), ("notes.txt", 3)];
    assert_eq!(
        places(&setup, "april"),
        april.map(|(name, at)| (name.to_owned(), Some(at)))
    );
    assert_eq!(places(&setup, "\"on renew\""), []);
    assert_eq!(places(&setup, "lease term").len(), 1);
    // The last word may be unfinished, any other may not.
    assert_eq!(places(&setup, "furth").len(), 1);
    assert_eq!(places(&setup, "furth term").len(), 0);
    assert_eq!(places(&setup, "* - \""), []);
    // The names of files are searched as before.
    assert_eq!(setup.names("lease"), ["lease.doc"]);
    assert!(snapshot(&setup.files) == before);
}

#[test]
fn other_languages_and_accents_are_found() {
    let (setup, _) = setup();
    setup.write("a.doc", "Le résumé est prêt");
    setup.write("b.doc", "यह किराया समझौता है");
    update(&setup);
    assert_eq!(places(&setup, "RESUME").len(), 1);
    assert_eq!(places(&setup, "किराया ").len(), 1);
    // A different vowel is a different word.
    assert_eq!(places(&setup, "कराया ").len(), 0);
}

#[test]
fn filters_apply_to_text_too() {
    let (setup, _) = setup();
    setup.write("a.doc", "shared words");
    setup.write("b.txt", "shared words");
    update(&setup);
    let query = SearchQuery {
        text: "shared".into(),
        extensions: vec!["txt".into()],
        limit: Some(1),
        ..Default::default()
    };
    let page = setup
        .engine
        .with(|index| index.search_contents(&query))
        .unwrap();
    assert_eq!(page.items[0].file.name, "b.txt");
    assert_eq!(page.next_cursor, None);
    let all = SearchQuery {
        extensions: Vec::new(),
        ..query
    };
    let first = setup
        .engine
        .with(|index| index.search_contents(&all))
        .unwrap();
    let second = SearchQuery {
        cursor: first.next_cursor.clone(),
        ..all
    };
    let second = setup
        .engine
        .with(|index| index.search_contents(&second))
        .unwrap();
    assert_ne!(first.items[0].id, second.items[0].id);
}

#[test]
fn only_new_and_changed_documents_are_read_again() {
    let (setup, reader) = setup();
    setup.write("a.doc", "quillfeather");
    setup.write("b.doc", "other");
    update(&setup);
    assert_eq!(reader.documents.load(Ordering::Relaxed), 2);
    assert!(update(&setup).is_none());

    setup.write("a.doc", "something new now");
    let job = update(&setup).unwrap();
    assert_eq!(job.files_seen, 1);
    assert_eq!(places(&setup, "quillfeather"), []);
    assert_eq!(places(&setup, "something").len(), 1);

    // An improved reader looks at everything once more.
    let better = Arc::new(Simple {
        version: 1,
        ..Simple::default()
    });
    let setup = reopen(setup, Some(Arc::clone(&better)));
    update(&setup);
    assert_eq!(better.documents.load(Ordering::Relaxed), 2);
    assert_eq!(places(&setup, "something").len(), 1);

    // One that is better at some files reads only those again, once.
    setup.write("song.doc", "la la la");
    update(&setup);
    let better = Arc::new(Simple {
        version: 1,
        songs: 1,
        ..Simple::default()
    });
    let setup = reopen(setup, Some(Arc::clone(&better)));
    assert_eq!(update(&setup).unwrap().files_seen, 1);
    assert_eq!(better.documents.load(Ordering::Relaxed), 1);
    assert!(update(&setup).is_none());
}

#[test]
fn text_goes_when_its_file_goes() {
    let (setup, _) = setup();
    for name in ["deleted", "skipped", "stays"] {
        setup.write(&format!("{name}.doc"), &format!("quillfeather{name}"));
    }
    setup.write("old name.doc", "quillfeathermoved");
    update(&setup);
    assert_eq!(places(&setup, "quillfeather").len(), 4);

    fs::remove_file(setup.files.join("deleted.doc")).unwrap();
    fs::rename(
        setup.files.join("old name.doc"),
        setup.files.join("new name.doc"),
    )
    .unwrap();
    let skipped = setup.files.join("skipped.doc");
    setup
        .engine
        .with(|index| {
            index.add_exclusion(None, neofile_core::ExclusionKind::Path, &display(&skipped))
        })
        .unwrap();
    update(&setup);
    let left: Vec<_> = places(&setup, "quillfeather")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(left, ["new name.doc", "stays.doc"]);

    let root = setup.engine.with(|index| index.list_roots()).unwrap()[0].id;
    setup.engine.with(|index| index.remove_root(root)).unwrap();
    let setup = reopen(setup, None);
    drop_engine_and_check(setup, "quillfeather");
}

fn drop_engine_and_check(setup: Setup, word: &str) {
    setup.engine.close();
    assert!(!index_holds(&setup, word), "the index still holds the text");
}

#[test]
fn switching_it_off_removes_the_text_and_stops_reading() {
    let (setup, reader) = setup();
    setup.write("a.doc", "quillfeather");
    update(&setup);
    setup.write("b.doc", "another quillfeather");
    reader.slow.store(true, Ordering::Relaxed);
    let root = setup.engine.with(|index| index.list_roots()).unwrap()[0].clone();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) < 2 {
        std::thread::sleep(Duration::from_millis(2));
    }
    let settings = setup
        .engine
        .with(|index| index.set_setting("search.contents", "off"))
        .unwrap();
    assert_eq!(settings["search.contents"], "off");
    // The document that was being read arrives too late.
    reader.slow.store(false, Ordering::Relaxed);
    let jobs = setup
        .engine
        .with(|index| index.list_scan_jobs(None))
        .unwrap();
    assert_eq!(
        wait(&setup.engine, jobs.items[0].id).state,
        JobState::Cancelled
    );
    assert_eq!(places(&setup, "quillfeather"), []);
    assert!(update(&setup).is_none());
    let refused = setup.engine.with(|index| index.read_documents());
    assert_eq!(refused.unwrap_err().code, ErrorCode::InvalidInput);
    assert!(
        !index_holds(&setup, "quillfeather") || {
            // What the log of changes still holds goes when the app closes.
            setup.engine.close();
            !index_holds(&setup, "quillfeather")
        }
    );

    let setup = reopen(setup, Some(reader));
    setup
        .engine
        .with(|index| index.set_setting("search.contents", "on"))
        .unwrap();
    let job = setup.engine.with(|index| index.read_documents()).unwrap();
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(places(&setup, "quillfeather").len(), 2);
}

#[test]
fn a_document_that_cannot_be_read_costs_only_itself() {
    let (setup, reader) = setup();
    setup.write("locked.doc", "LOCKED quillfeather");
    setup.write("partly.doc", "CUT here");
    setup.write("good.doc", "fine");
    let job = update(&setup).unwrap();
    assert_eq!((job.state, job.errors), (JobState::Completed, 1));
    assert_eq!(setup.reasons(&job)[0].0, "password_protected");
    // Nothing of it is kept, and it is not tried again until it changes.
    assert_eq!(places(&setup, "half"), []);
    assert!(update(&setup).is_none());
    assert_eq!(reader.documents.load(Ordering::Relaxed), 3);
    let summary = setup
        .engine
        .with(|index| index.text_summary())
        .unwrap()
        .unwrap();
    assert_eq!((summary.read, summary.partial, summary.problems), (2, 1, 1));
    let locked = setup.find("locked")[0].id;
    let details = setup.engine.with(|index| index.get_file(locked)).unwrap();
    assert_eq!(
        details.text.unwrap().problem.as_deref(),
        Some("password_protected")
    );
    let partly = setup.find("partly")[0].id;
    let details = setup.engine.with(|index| index.get_file(partly)).unwrap();
    assert!(details.text.unwrap().partial);
}

#[test]
fn without_a_reader_nothing_is_read_or_offered() {
    let setup = Setup::new();
    setup.write("a.doc", "quillfeather");
    assert!(update(&setup).is_none());
    assert_eq!(
        setup.engine.with(|index| index.text_summary()).unwrap(),
        None
    );
    let refused = setup.engine.with(|index| index.read_documents());
    assert_eq!(refused.unwrap_err().code, ErrorCode::NotFound);

    // One that cannot start ends the job and blames no document.
    let broken = Arc::new(Simple {
        missing: true,
        ..Simple::default()
    });
    let setup = reopen(setup, Some(broken));
    let job = update(&setup).unwrap();
    assert_eq!((job.state, job.errors), (JobState::Failed, 0));
    let file = setup.find("a.doc")[0].id;
    assert_eq!(
        setup
            .engine
            .with(|index| index.get_file(file))
            .unwrap()
            .text,
        None
    );
}

#[test]
fn reading_goes_on_after_the_app_was_closed() {
    let (setup, reader) = setup();
    for number in 0..5 {
        setup.write(&format!("{number}.doc"), "words");
    }
    reader.slow.store(true, Ordering::Relaxed);
    let root = setup.add();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) < 1 {
        std::thread::sleep(Duration::from_millis(2));
    }
    let again = Arc::new(Simple::default());
    let setup = reopen(setup, Some(again));
    let jobs = setup
        .engine
        .with(|index| index.list_scan_jobs(None))
        .unwrap();
    assert_eq!(jobs.items[0].kind, JobKind::Texts);
    assert_eq!(
        wait(&setup.engine, jobs.items[0].id).state,
        JobState::Completed
    );
    assert_eq!(places(&setup, "words").len(), 5);
}

#[test]
fn a_document_is_shown_in_parts_as_plain_text() {
    let (setup, _) = setup();
    let pages: Vec<String> = (1..=450)
        .map(|page| format!("page{page} \u{1}<b>bold</b>\u{2}"))
        .collect();
    setup.write("long.doc", &pages.join("\n\n"));
    update(&setup);
    let hit = hits(&setup, "page300 ").remove(0);
    let read = |at, backwards| {
        setup
            .engine
            .with(|index| index.read_text(hit.file.id, "page300 ", at, backwards))
            .unwrap()
    };
    let shown = read(Some(hit.id), false);
    assert_eq!(shown.items.len(), 151);
    assert!(shown.has_earlier && !shown.has_later);
    assert!(shown.items[0].text[0].hit);
    // Control characters are gone, so nothing in a document can pose as a match.
    assert_eq!(plain(&shown.items[0].text), "page300 <b>bold</b>");
    assert_eq!(shown.items[1].text.len(), 1);

    let earlier = read(Some(hit.id), true);
    assert_eq!(earlier.items.len(), 200);
    assert_eq!(earlier.items.last().unwrap().place.number, Some(299));
    assert!(earlier.has_earlier && earlier.has_later);
    let start = read(None, false);
    assert_eq!(start.items[0].place.number, Some(1));
    assert!(!start.has_earlier && start.has_later);
}

/// Sentences that are the same each time, with some of them replaced.
fn letter(replaced: std::ops::Range<usize>, by: &str) -> String {
    (0..60)
        .map(|at| {
            if replaced.contains(&at) {
                format!("{by} number {at} is new here and says something else.\n")
            } else {
                format!(
                    "Clause {at} binds tenant {} and owner {}.\n",
                    at * 7,
                    at * 11
                )
            }
        })
        .collect()
}

/// "first <- other: percentage", with what was found about the text and the name.
fn alike(setup: &Setup) -> Vec<String> {
    let page = setup.engine.list_similar(None).unwrap();
    let mut lines: Vec<String> = page
        .items
        .iter()
        .flat_map(|group| {
            group.others.iter().map(|other| {
                format!(
                    "{} <- {}: {}{}{}",
                    group.file.name,
                    other.file.name,
                    other.percent,
                    if other.same_text { " same text" } else { "" },
                    if other.same_name { " same name" } else { "" }
                )
            })
        })
        .collect();
    lines.sort();
    lines
}

/// Gives a file a date, so that the order of the documents is known.
fn date(setup: &Setup, name: &str, day: u64) {
    let file = File::options()
        .write(true)
        .open(setup.files.join(name))
        .unwrap();
    file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(86_400 * (10_000 + day)))
        .unwrap();
}

#[test]
fn similar_documents_are_found_with_the_reason_and_compared() {
    let (setup, reader) = setup();
    setup.write("lease-v1.doc", &letter(0..0, ""));
    setup.write("lease-v2.doc", &letter(5..8, "Paragraph"));
    setup.write("contract.txt", &letter(0..0, "").replace('\n', "  \n"));
    setup.write("exact copy.doc", &letter(0..0, ""));
    setup.write("unrelated.doc", &letter(0..60, "Chapter"));
    setup.write("short.txt", "Too short to compare.");
    setup.write("short 2.txt", "Too short to compare.");
    for (day, name) in [
        "lease-v1.doc",
        "lease-v2.doc",
        "contract.txt",
        "exact copy.doc",
        "unrelated.doc",
    ]
    .into_iter()
    .enumerate()
    {
        date(&setup, name, day as u64);
    }
    update(&setup).unwrap();
    let found = alike(&setup);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(found[0], "lease-v1.doc <- contract.txt: 100 same text");
    assert_eq!(found[1], "lease-v1.doc <- exact copy.doc: 100 same text");
    let version = &found[2];
    assert!(
        version.starts_with("lease-v1.doc <- lease-v2.doc: ") && version.ends_with(" same name")
    );
    let percent: i64 = version
        .split(' ')
        .find_map(|word| word.parse().ok())
        .unwrap();
    assert!((80..=95).contains(&percent), "{version}");

    // Once copies were looked for, an exact copy is left to that list.
    let copies = setup.engine.with(|index| index.find_duplicates()).unwrap();
    wait(&setup.engine, copies.id);
    assert_eq!(alike(&setup).len(), 2);

    let id = |name: &str| {
        let rows = setup.find(name);
        rows.iter().find(|row| row.name == name).unwrap().id
    };
    let (one, two) = (id("lease-v1.doc"), id("lease-v2.doc"));
    let comparison = setup
        .engine
        .compare_files(one, two, Default::default())
        .unwrap();
    assert_eq!((comparison.changes, comparison.cut), (1, false));
    assert_eq!(comparison.right.name, "lease-v2.doc");
    let changed: Vec<_> = comparison
        .rows
        .iter()
        .filter(|row| row.change.is_some())
        .collect();
    assert_eq!(changed.len(), 3);
    assert_eq!(
        plain(&changed[0].right.as_ref().unwrap().text),
        "Paragraph number 5 is new here and says something else."
    );
    assert_eq!(
        setup
            .engine
            .compare_files(one, one, Default::default())
            .unwrap()
            .changes,
        0
    );
    let image = setup
        .engine
        .compare_files(one, 999_999, Default::default())
        .unwrap_err();
    assert_eq!(image.code, ErrorCode::NotFound);

    // An index from before this existed: the prints are made from the stored text, without the files.
    let read = reader.documents.load(Ordering::Relaxed);
    let setup = reopen(setup, None);
    let data = setup.temp.path().join("data").join("index.db");
    let before = alike(&setup);
    let raw = rusqlite::Connection::open(data).unwrap();
    raw.execute("DELETE FROM document_prints", []).unwrap();
    drop(raw);
    assert!(alike(&setup).is_empty());
    let setup = reopen(setup, Some(Arc::clone(&reader)));
    assert_eq!(update(&setup).unwrap().state, JobState::Completed);
    assert_eq!(alike(&setup), before);
    assert_eq!(reader.documents.load(Ordering::Relaxed), read);

    // Switching document text off takes the prints with it.
    setup
        .engine
        .with(|index| index.set_setting("search.contents", "off"))
        .unwrap();
    assert!(alike(&setup).is_empty());
    let left: i64 = rusqlite::Connection::open(setup.temp.path().join("data").join("index.db"))
        .unwrap()
        .query_row("SELECT count(*) FROM document_prints", [], |row| row.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn a_document_keeps_its_text_and_tags_when_it_is_moved_and_moved_back() {
    let (setup, reader) = setup();
    setup.write("letter.txt", "a quince tree");
    setup.write("other.csv", "a plum tree");
    update(&setup);
    let engine = &setup.engine;
    let file = setup.find("letter.txt")[0].id;
    engine
        .with(|index| index.set_file_groups(file, &[], &["garden".into()], ""))
        .unwrap();
    let idle = || {
        let mut quiet = 0;
        while quiet < 20 {
            let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
            let busy = |job: &ScanJob| matches!(job.state, JobState::Queued | JobState::Running);
            quiet = if jobs.items.iter().any(busy) {
                0
            } else {
                quiet + 1
            };
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let holds = |folder: &str| {
        let hits = hits(&setup, "quince");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file.id, file, "it is still the same file");
        assert!(hits[0].file.display_folder.ends_with(folder), "{folder}");
        let group = engine.with(|index| index.list_groups()).unwrap()[0].id;
        let tagged = engine.with(|index| index.list_group_files(group, None));
        assert_eq!(tagged.unwrap().items[0].file.id, file);
    };
    let read = reader.documents.load(Ordering::Relaxed);
    let folder = engine.loose_folders().unwrap()[0].id;

    // Reading documents is still going on when the move is approved.
    setup.write("late.txt", "a pear tree");
    reader.slow.store(true, Ordering::Relaxed);
    let root = engine.with(|index| index.list_roots()).unwrap()[0].clone();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) == read {
        std::thread::sleep(Duration::from_millis(2));
    }
    let plan = engine.plan_moves(folder, SortBy::Type).unwrap();
    let numbers: Vec<i64> = plan.items.iter().map(|item| item.number).collect();
    let moves = engine.approve_moves(plan.id, &numbers).unwrap();
    assert_eq!(moves.state, JobState::Queued);
    std::thread::sleep(Duration::from_millis(50));
    assert!(setup.files.join("letter.txt").exists());
    reader.slow.store(false, Ordering::Relaxed);
    assert_eq!(wait(engine, moves.id).files_seen, 3);
    idle();
    holds("Documents");

    let change = engine.list_changes(None).unwrap().items[0].id;
    let back = engine.undo_change(change).unwrap();
    assert_eq!(wait(engine, back.id).files_seen, 3);
    idle();
    holds("files");
    // Only the late one had to be read. Moving is not a change.
    assert_eq!(reader.documents.load(Ordering::Relaxed), read + 1);
}

fn choose_languages(setup: &Setup, value: &str) {
    setup
        .engine
        .with(|index| index.set_setting("scan.ocr", value))
        .unwrap();
}

fn read_documents(setup: &Setup) {
    let job = setup.engine.with(|index| index.read_documents()).unwrap();
    let job = wait(&setup.engine, job.id);
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
}

#[test]
fn scanned_pages_are_read_only_when_chosen_and_nothing_else_is_read_again() {
    let (setup, reader) = setup();
    setup.write("scan.doc", "SCAN lease");
    setup.write("plain.doc", "a lease with stored text");
    update(&setup).unwrap();
    assert_eq!(places(&setup, "lease").len(), 1);
    let summary = || {
        let summary = setup.engine.with(|index| index.text_summary()).unwrap();
        let summary = summary.unwrap();
        assert!(summary.scans);
        (summary.read, summary.partial, summary.problems)
    };
    assert_eq!(summary(), (2, 1, 0));

    let count = || reader.documents.load(Ordering::Relaxed);
    choose_languages(&setup, "eng");
    read_documents(&setup);
    assert_eq!(count(), 3);
    assert_eq!(hits(&setup, "eng")[0].place.confidence, Some(80.0));
    assert_eq!(summary(), (2, 0, 0));

    choose_languages(&setup, "eng+hin");
    read_documents(&setup);
    assert_eq!((count(), hits(&setup, "hin").len()), (4, 1));

    // The same choice again changes nothing, and neither does switching it off.
    choose_languages(&setup, "eng+hin");
    choose_languages(&setup, "off");
    read_documents(&setup);
    assert_eq!((count(), hits(&setup, "hin").len()), (4, 1));
    assert!(
        setup
            .engine
            .with(|index| index.set_setting("scan.ocr", "eng+--help"))
            .is_err()
    );
}

#[test]
fn photos_are_read_only_when_chosen_and_again_in_other_languages() {
    let (setup, reader) = setup();
    setup.write("letter.jpg", "SCAN rent");
    let root = setup.add();
    setup.scan(&root);
    let photos = |value: &str| {
        setup
            .engine
            .with(|index| index.set_setting("scan.photos", value))
            .unwrap();
    };
    let read = || reader.documents.load(Ordering::Relaxed);
    // Neither choice is enough alone, and nothing is said about photos that were not read.
    photos("on");
    assert!(update(&setup).is_none());
    photos("off");
    choose_languages(&setup, "eng");
    assert!(update(&setup).is_none());
    assert_eq!(read(), 0);
    let file = setup.find("letter").remove(0).id;
    let details = setup.engine.with(|index| index.get_file(file)).unwrap();
    assert!(details.text.is_none());

    photos("on");
    read_documents(&setup);
    assert_eq!((read(), hits(&setup, "eng rent").len()), (1, 1));
    choose_languages(&setup, "eng+hin");
    read_documents(&setup);
    assert_eq!((read(), hits(&setup, "hin rent").len()), (2, 1));
    // Switched off, no other photo is read, and what was found stays.
    photos("off");
    setup.write("other.jpg", "SCAN rent");
    setup.scan(&root);
    choose_languages(&setup, "eng");
    assert!(update(&setup).is_none());
    assert_eq!((read(), hits(&setup, "hin rent").len()), (2, 1));
}

#[test]
fn a_choice_made_while_a_scanned_page_is_read_still_counts() {
    let (setup, reader) = setup();
    choose_languages(&setup, "eng");
    setup.write("scan.doc", "SCAN lease");
    reader.slow.store(true, Ordering::Relaxed);
    let root = setup.add();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(Duration::from_millis(2));
    }
    choose_languages(&setup, "eng+hin");
    let job = setup.engine.with(|index| index.read_documents()).unwrap();
    reader.slow.store(false, Ordering::Relaxed);
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(hits(&setup, "hin").len(), 1);
}

#[test]
fn a_pause_does_not_wait_for_a_long_document_and_loses_nothing() {
    let (setup, reader) = setup();
    setup.write("long.doc", "the lease");
    reader.slow.store(true, Ordering::Relaxed);
    let root = setup.add();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(Duration::from_millis(2));
    }
    let job = setup.engine.with(|index| index.read_documents()).unwrap();
    setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    // Stopped: it is not being read any more, and does not start again by itself.
    assert_eq!(reader.documents.load(Ordering::Relaxed), 1);
    reader.slow.store(false, Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(50));
    assert!(hits(&setup, "lease").is_empty());
    setup
        .engine
        .with(|index| index.resume_scan(job.id))
        .unwrap();
    let job = wait(&setup.engine, job.id);
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
    assert_eq!(hits(&setup, "lease").len(), 1);
}

#[test]
fn quiet_hours_stop_a_long_scanned_document_which_is_read_later() {
    let around = Arc::new(Mutex::new(Surroundings {
        on_battery: false,
        battery: None,
        full_screen: false,
        minute: 600,
    }));
    let reader = Arc::new(Simple::default());
    reader.slow.store(true, Ordering::Relaxed);
    let Setup {
        engine,
        temp,
        files,
    } = Setup::new();
    drop(engine);
    let seen = Arc::clone(&around);
    let parts = Parts {
        reader: Some(Arc::clone(&reader) as Arc<dyn DocumentReader>),
        look: Some(Arc::new(move || *seen.lock().unwrap())),
        ..Parts::default()
    };
    let engine =
        Engine::open_with(&temp.path().join("data"), SystemFolders::default(), parts).unwrap();
    let setup = Setup {
        engine,
        temp,
        files,
    };
    setup.write("book.doc", "the whole book");
    setup
        .engine
        .with(|index| index.set_setting("performance.quietHours", "22:00-07:00"))
        .unwrap();
    let root = setup.add();
    setup.scan(&root);
    while reader.documents.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(Duration::from_millis(2));
    }
    let job = setup.engine.with(|index| index.read_documents()).unwrap();
    around.lock().unwrap().minute = 23 * 60;
    let held = || setup.engine.with(|index| index.scan_job(job.id)).unwrap();
    for _ in 0..500 {
        if held().held.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(held().held.is_some());
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(reader.documents.load(Ordering::Relaxed), 1);
    assert!(hits(&setup, "book").is_empty());
    reader.slow.store(false, Ordering::Relaxed);
    around.lock().unwrap().minute = 600;
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(reader.documents.load(Ordering::Relaxed), 2);
    assert_eq!(hits(&setup, "whole").len(), 1);
}

#[test]
fn documents_that_needed_more_memory_are_read_again_when_they_may_use_more() {
    let (setup, reader) = setup();
    let limit = |value: &str| {
        setup
            .engine
            .with(|index| index.set_setting("performance.memoryLimit", value))
    };
    assert_eq!(limit("256").unwrap()["performance.memoryLimit"], "256");
    for bad in ["", "0", "300", "-1", "256 "] {
        assert!(limit(bad).is_err(), "{bad}");
    }
    setup.write("a.doc", "LARGE lease");
    setup.write("b.doc", "HALF lease");
    setup.write("c.doc", "small lease");
    setup.write("d.doc", "LOCKED");
    let job = update(&setup).unwrap();
    assert_eq!((job.state, job.errors), (JobState::Completed, 2));
    assert_eq!(reader.memory.load(Ordering::Relaxed), 256 << 20);
    let named = |text: &str| -> Vec<String> {
        places(&setup, text)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(named("lease"), ["c.doc"]);
    // The same or less cannot help, so nothing is read again.
    let count = || reader.documents.load(Ordering::Relaxed);
    limit("256").unwrap();
    assert!(update(&setup).is_none());
    assert_eq!(count(), 4);
    // Only the two that were short of memory are.
    limit("512").unwrap();
    let job = update(&setup).unwrap();
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
    assert_eq!(count(), 6);
    assert_eq!(named("lease"), ["a.doc", "b.doc", "c.doc"]);
    limit("256").unwrap();
    assert!(update(&setup).is_none());
    limit("auto").unwrap();
    assert!(update(&setup).is_none());
    assert_eq!(count(), 6);
}

#[test]
fn a_transcript_is_found_with_its_time_and_stays_with_its_version_of_the_file() {
    let (setup, _) = setup();
    setup.write("song.txt", "Title: Harbour");
    setup.write("letter.txt", "no recording");
    update(&setup);
    let id = |name: &str| setup.find(name)[0].id;
    let song = id("song.txt");
    assert!(setup.engine.open_recording(id("letter.txt")).is_err());
    let said = |second: u64, text: &str| neofile_core::Spoken {
        start_ms: second * 1000,
        end_ms: second * 1000 + 900,
        text: text.into(),
    };
    let write = |spoken: &[neofile_core::Spoken], complete| {
        let recording = setup.engine.open_recording(song)?;
        setup
            .engine
            .store_transcript(song, &recording, spoken, complete)
    };
    let first = [
        said(0, "Thanks for joining"),
        said(195, "the deadline is in March"),
    ];
    assert_eq!(write(&first, true).unwrap(), 2);
    let found = hits(&setup, "deadline");
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].place.kind, found[0].place.number),
        (PlaceKind::Time, Some(195))
    );
    // The title is still there.
    assert_eq!(hits(&setup, "Harbour").len(), 1);

    // Another transcript takes the place of the first.
    let second = [said(7, "the closing date is in March")];
    assert_eq!(write(&second, false).unwrap(), 1);
    assert!(hits(&setup, "deadline").is_empty());
    let details = setup.engine.with(|index| index.get_file(song)).unwrap();
    assert!(details.recording && details.text.unwrap().partial);

    // A better reader reads the title again and leaves the transcript alone.
    let better = Arc::new(Simple {
        songs: 2,
        ..Simple::default()
    });
    let setup = reopen(setup, Some(Arc::clone(&better)));
    update(&setup);
    assert!(better.documents.load(Ordering::Relaxed) > 0);
    assert_eq!(places(&setup, "closing"), [("song.txt".into(), Some(7))]);
    assert_eq!(hits(&setup, "Harbour").len(), 1);

    // Another version of the file is another recording.
    let old = setup.engine.open_recording(song).unwrap();
    setup.write("song.txt", "Title: Harbour, and now longer");
    let late = setup.engine.store_transcript(song, &old, &second, true);
    assert_eq!(late.unwrap_err().code, ErrorCode::Unavailable);
    update(&setup);
    assert!(hits(&setup, "closing").is_empty());
    assert_eq!(hits(&setup, "longer").len(), 1);
}

#[test]
fn a_very_long_transcript_does_not_slow_search() {
    let (setup, _) = setup();
    setup.write("song.txt", "Title: Harbour");
    update(&setup);
    let song = setup.find("song.txt")[0].id;
    // Ten hours, a sentence every four seconds.
    let spoken: Vec<_> = (0..9_000)
        .map(|at| neofile_core::Spoken {
            start_ms: at * 4_000,
            end_ms: at * 4_000 + 3_900,
            text: format!("sentence {at} about the harbour and the ships in it"),
        })
        .collect();
    let recording = setup.engine.open_recording(song).unwrap();
    let begin = std::time::Instant::now();
    let kept = setup
        .engine
        .store_transcript(song, &recording, &spoken, true);
    println!("{} passages kept in {:?}", kept.unwrap(), begin.elapsed());
    let begin = std::time::Instant::now();
    assert_eq!(hits(&setup, "\"sentence 8888\"").len(), 1);
    println!("found in {:?}", begin.elapsed());
    assert!(begin.elapsed() < Duration::from_secs(1));
}

/// What a question gets, with the place of each text.
fn asked(setup: &Setup, words: &str) -> Vec<(String, Option<i64>, String)> {
    let go = AtomicBool::new(false);
    let found =
        setup
            .engine
            .text_for_question("anything", Some(words), &Within::default(), 10, &go);
    found
        .unwrap()
        .into_iter()
        .map(|one| (one.file.name, one.place.number, one.text))
        .collect()
}

#[test]
fn words_split_at_the_end_of_a_line_are_found_and_shown_where_they_are() {
    let (setup, _) = setup();
    setup.write(
        "policy.doc",
        "One.\n\nThe yearly insur-\nance costs 75 pounds.",
    );
    setup.write("whole.doc", "Our insurance is good.");
    update(&setup).unwrap();
    // The place that has the word as it was typed comes first.
    let found = hits(&setup, "insurance");
    let names: Vec<_> = found.iter().map(|hit| hit.file.name.as_str()).collect();
    assert_eq!(names, ["whole.doc", "policy.doc"]);
    assert_eq!(found[1].place.number, Some(2));
    assert!(
        found[1]
            .snippet
            .iter()
            .any(|part| part.hit && part.text == "insurance")
    );
    // Page by page, nothing is missed or listed twice.
    let page = |cursor: Option<String>| {
        let query = SearchQuery {
            text: "insurance".into(),
            limit: Some(1),
            cursor,
            ..Default::default()
        };
        setup
            .engine
            .with(|index| index.search_contents(&query))
            .unwrap()
    };
    let first = page(None);
    let second = page(first.next_cursor.clone());
    assert_eq!(first.items[0].file.name, "whole.doc");
    assert_eq!(second.items[0].file.name, "policy.doc");
    assert_eq!(second.next_cursor, None);
    // The preview keeps the text as it is in the file.
    let text = setup
        .engine
        .with(|index| index.read_text(found[1].file.id, "", None, false))
        .unwrap();
    assert!(plain(&text.items[1].text).contains("insur-\nance"));
}

#[test]
fn a_question_gets_cleaned_pieces_and_a_copy_takes_no_place() {
    let (setup, _) = setup();
    setup.write(
        "rates.txt",
        "Rates\n\nThe o\u{fb03}ce rent is 900 pounds.\n",
    );
    setup.write(
        "rates copy.txt",
        "Rates\n\nThe office rent is  900 pounds.\n",
    );
    update(&setup).unwrap();
    let found = asked(&setup, "\"office\"");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].2, "Rates\n\nThe office rent is 900 pounds.");
}

#[test]
fn an_index_from_before_there_were_pieces_answers_at_once_and_gets_them() {
    let (setup, reader) = setup();
    setup.write("rates.txt", "The office rent is 900 pounds.\n");
    update(&setup).unwrap();
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    let count = |sql: &str| {
        let index = rusqlite::Connection::open(temp.path().join("data").join("index.db")).unwrap();
        index
            .query_row(sql, [], |row| row.get::<_, i64>(0))
            .unwrap()
    };
    let index = rusqlite::Connection::open(temp.path().join("data").join("index.db")).unwrap();
    index
        .execute_batch("DELETE FROM pieces; UPDATE documents SET pieces = 0;")
        .unwrap();
    drop(index);
    assert_eq!(count("SELECT count(*) FROM pieces"), 0);
    let before = reader.documents.load(Ordering::Relaxed);
    let engine = open_with(temp.path(), Some(Arc::clone(&reader)));
    let setup = Setup {
        engine,
        temp,
        files,
    };
    assert_eq!(asked(&setup, "\"office\"").len(), 1);
    update(&setup);
    assert_eq!(asked(&setup, "\"office\"").len(), 1);
    // From the text that was there, without opening the file.
    assert_eq!(reader.documents.load(Ordering::Relaxed), before);
    let index =
        rusqlite::Connection::open(setup.temp.path().join("data").join("index.db")).unwrap();
    let made: i64 = index
        .query_row("SELECT count(*) FROM pieces", [], |row| row.get(0))
        .unwrap();
    assert_eq!(made, 1);
}

#[test]
fn words_that_stand_together_come_first() {
    let (setup, _) = setup();
    setup.write("apart.txt", "fee, annual: no fee, annual or not\n");
    setup.write(
        "together.txt",
        "In the long list of everything that members pay, the annual fee is the largest by far.\n",
    );
    update(&setup).unwrap();
    let names = |text: &str| -> Vec<String> {
        let page = setup
            .engine
            .with(|index| {
                index.search_contents(&SearchQuery {
                    text: text.into(),
                    ..SearchQuery::default()
                })
            })
            .unwrap();
        page.items.into_iter().map(|hit| hit.file.name).collect()
    };
    assert_eq!(names("annual fee "), ["together.txt", "apart.txt"]);
    assert_eq!(names("annual fee"), ["together.txt", "apart.txt"]);
    assert_eq!(names("\"annual fee\""), ["together.txt"]);
}

#[test]
fn a_question_keeps_to_its_file_folder_and_type_and_never_finds_what_is_gone() {
    let (setup, _) = setup();
    setup.write("a.txt", "The rent of the flat is 900 pounds.\n");
    setup.write("b.doc", "The rent of the shop is 700 pounds.\n");
    update(&setup).unwrap();
    let ask = |within: &Within| -> Vec<String> {
        let go = AtomicBool::new(false);
        let found = setup
            .engine
            .text_for_question("rent", Some("\"rent\""), within, 10, &go);
        let mut names: Vec<String> = found
            .unwrap()
            .into_iter()
            .map(|one| one.file.name)
            .collect();
        names.sort();
        names
    };
    let everywhere = Within::default();
    assert_eq!(ask(&everywhere), ["a.txt", "b.doc"]);
    let id = |name: &str| setup.find(name)[0].id;
    let (a, b) = (id("a.txt"), id("b.doc"));
    for (file, name) in [(a, "a.txt"), (b, "b.doc")] {
        let within = Within {
            file_id: Some(file),
            ..Within::default()
        };
        assert_eq!(ask(&within), [name]);
    }
    let within = Within {
        extensions: vec!["doc".into()],
        ..Within::default()
    };
    assert_eq!(ask(&within), ["b.doc"]);
    let within = Within {
        root_id: Some(99),
        ..Within::default()
    };
    assert!(ask(&within).is_empty());
    // Changed, deleted and moved.
    setup.write(
        "a.txt",
        "Nothing about money, and longer than before it was changed.\n",
    );
    fs::rename(setup.files.join("b.doc"), setup.files.join("c.doc")).unwrap();
    update(&setup);
    assert_eq!(ask(&everywhere), ["c.doc"]);
    fs::remove_file(setup.files.join("c.doc")).unwrap();
    update(&setup);
    assert!(ask(&everywhere).is_empty());
}

#[test]
fn a_rare_word_weighs_more_and_a_misspelt_one_is_recognised() {
    let (setup, _) = setup();
    for number in 0..20 {
        setup.write(
            &format!("{number}.txt"),
            &format!("The meeting of group {number}.\n"),
        );
    }
    setup.write("one.txt", "The passport lies in the drawer.\n");
    update(&setup).unwrap();
    let words = ["meeting", "passport", "pasport", "zebra"].map(str::to_owned);
    let known = setup
        .engine
        .with(|index| index.known_words(&words))
        .unwrap();
    assert!(known[1].weight > 2.0 * known[0].weight);
    assert_eq!(known[2].meant, ["passport"]);
    assert!(known[0].meant.is_empty() && known[3].meant.is_empty());
}
