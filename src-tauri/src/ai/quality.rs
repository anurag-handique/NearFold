//! How good and how fast every way of searching is, measured with made-up files and searches whose right results are
//! known. Everything goes the way it goes in the app, up to the files that the person sees.

use super::tests::{PlainText, until};
use super::{FOUND, QuestionState, QuestionView, looked_up, nearest, passages, related, text_for};
use neofile_assistant as assistant;
use neofile_core::{
    Engine, FileRow, JobKind, JobState, MeaningModel, Parts, SearchQuery, SystemFolders, Within,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const SEARCHES: &str = include_str!("../../tests/data/searches.tsv");

/// A search, with the files that it must find and those that it may show as well.
struct Case {
    how: &'static str,
    text: String,
    wanted: Vec<String>,
    may: Vec<String>,
}

#[derive(Default)]
struct Files {
    /// Path, text and key.
    all: Vec<(String, String, String)>,
}

impl Files {
    fn add(&mut self, key: &str, path: &str, text: &str) {
        self.all.push((path.into(), text.into(), key.into()));
    }
}

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).unwrap()
}

/// `hard` adds the searches that share no word with their document, which only a model can find.
fn made_up(hard: bool) -> (Files, Vec<Case>) {
    let (mut files, mut cases) = (Files::default(), Vec::new());
    let json = |line: &str| serde_json::from_str::<serde_json::Value>(line).unwrap();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    for line in read("research/local-ai/data/passages.jsonl").lines() {
        let one = json(line);
        let title = text(&one["t"]);
        let name: String = title
            .chars()
            .filter(|c| !r#"<>:"/\|?*"#.contains(*c))
            .collect();
        files.add(
            &text(&one["id"]),
            &format!("Papers/{}/{name}.txt", text(&one["g"])),
            &format!("{title}\n\n{}", text(&one["x"])),
        );
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/answer-eval/data/documents");
    let mut documents: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|one| one.unwrap().path())
        .collect();
    documents.sort();
    for path in documents {
        let key = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = fs::read_to_string(&path).unwrap();
        files.add(&key, &format!("Letters/{key}.txt"), &text);
    }
    let ask = |text: String, wanted: Vec<String>| Case {
        how: "ask",
        text,
        wanted,
        may: Vec::new(),
    };
    for line in read("research/local-ai/data/questions.jsonl").lines() {
        let one = json(line);
        let gold: Vec<String> = one["gold"].as_array().unwrap().iter().map(text).collect();
        // A question in another language than its document shares no word with it either.
        if !gold.is_empty() && (hard || one["k"] != "x") {
            cases.push(ask(text(&one["q"]), gold));
        }
    }
    for one in json(&read("crates/answer-eval/data/questions.json"))
        .as_array()
        .unwrap()
    {
        let mut gold: Vec<String> = one["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|source| {
                text(&source["document"])
                    .split('.')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        gold.dedup();
        if !gold.is_empty() && (hard || one["kind"] != "other_language") {
            cases.push(ask(text(&one["question"]), gold));
        }
    }
    if hard {
        for line in read("research/local-ai/data/hard-searches.tsv").lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            for how in ["ask", "sense"] {
                cases.push(Case {
                    how,
                    ..ask(parts[2].into(), vec![parts[1].into()])
                });
            }
        }
    }
    for line in SEARCHES.lines().filter(|line| !line.starts_with('#')) {
        let parts: Vec<&str> = line.split('\t').collect();
        let [how, first, second, third] = parts[..] else {
            panic!("{line}")
        };
        let list = |text: &str| -> Vec<String> {
            text.split(',')
                .filter(|one| !one.is_empty())
                .map(str::to_owned)
                .collect()
        };
        match how {
            "file" => files.add(first, second, &third.replace("\\n", "\n")),
            "copy" => {
                let text = files
                    .all
                    .iter()
                    .find(|(.., key)| key == third)
                    .unwrap()
                    .1
                    .clone();
                files.add(first, second, &text);
            }
            _ => cases.push(Case {
                how: ["name", "text", "ask", "near", "none", "sense"]
                    .into_iter()
                    .find(|one| *one == how)
                    .unwrap(),
                text: first.into(),
                wanted: list(second),
                may: list(third),
            }),
        }
    }
    cases.retain(|case| hard || case.how != "sense");
    others(&mut files);
    (files, cases)
}

/// Files about nothing that is searched, in the words that every office uses.
fn others(files: &mut Files) {
    const WORDS: &[&str] = &[
        "meeting", "team", "project", "number", "date", "total", "office", "report", "water",
        "open", "change", "service", "time", "people", "name", "cost", "paid", "week", "room",
        "table", "phone", "order", "house", "book", "point", "station", "paper", "school", "start",
        "list", "number", "day", "month", "group", "question", "answer", "system", "next", "first",
        "send", "call", "desk", "agenda", "draft", "summary",
    ];
    // Always the same ones, so that two runs can be compared.
    let mut state = 7_u64;
    let mut pick = |most: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % most as u64) as usize
    };
    for at in 0..150 {
        let mut text = String::new();
        for _ in 0..6 {
            let words: Vec<&str> = (0..8 + pick(6)).map(|_| WORDS[pick(WORDS.len())]).collect();
            write!(text, "The {}. ", words.join(" ")).unwrap();
        }
        let name = format!("{} {}", WORDS[pick(WORDS.len())], WORDS[pick(WORDS.len())]);
        files.add("", &format!("Other/{}/{name} {at}.txt", at % 9), &text);
    }
}

fn open(temp: &Path, files: &Files, meaning: Option<Arc<dyn MeaningModel>>) -> Engine {
    let folder = temp.join("files");
    let known = folder.exists();
    if !known {
        for (path, text, _) in &files.all {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    let last = if meaning.is_some() {
        JobKind::Meaning
    } else {
        JobKind::Texts
    };
    let parts = Parts {
        reader: Some(Arc::new(PlainText)),
        meaning,
        ..Parts::default()
    };
    let engine = Engine::open_with(&temp.join("data"), SystemFolders::default(), parts).unwrap();
    if !known {
        if last == JobKind::Meaning {
            engine
                .with(|index| index.set_setting("search.meaning", "on"))
                .unwrap();
        }
        let root = engine.with(|index| index.add_root(&folder)).unwrap();
        engine.with(|index| index.start_scan(root.id)).unwrap();
        until(600, || {
            let jobs = engine
                .with(|index| index.list_scan_jobs(None))
                .unwrap()
                .items;
            let done = |job: &neofile_core::ScanJob| job.state == JobState::Completed;
            (jobs.iter().any(|job| job.kind == last) && jobs.iter().all(done)).then_some(())
        });
    }
    engine
}

fn view(question: &str) -> QuestionView {
    QuestionView {
        id: 1,
        question: question.into(),
        state: QuestionState::Searching,
        model: None,
        about: false,
        act: None,
        statements: Vec::new(),
        sources: Vec::new(),
        why: None,
        closest: Vec::new(),
        files: Vec::new(),
        problem: None,
    }
}

/// Simple questions in one message are answered together, and without the model only if that is true of each.
fn assert_several(engine: &Engine) {
    let ask = |question: &str| {
        let done = super::several(engine, &view(question), None, &AtomicBool::new(false));
        done.map(|done| {
            done.statements
                .into_iter()
                .map(|one| one.text)
                .collect::<Vec<_>>()
        })
    };
    let both = ask("What is 15% of 200? What is today's date?").unwrap();
    assert!(
        both.len() == 2 && both[0].contains("= 30") && both[1].contains(" 20"),
        "{both:?}"
    );
    assert_eq!(
        ask("How many PDFs do I have? Thanks! What is 3.5 + 1?")
            .unwrap()
            .len(),
        3
    );
    assert!(ask("What is 15% of 200? Why did the landlord raise the rent?").is_none());
    assert!(ask("What is today's date?").is_none());
}

/// What the person sees for a question while, or instead of, an answer.
fn asked(engine: &Engine, question: &str) -> Vec<FileRow> {
    let cancel = AtomicBool::new(false);
    let view = view(question);
    if let Some(done) = looked_up(engine, &view, None, &cancel) {
        return done.files.into_iter().map(|one| one.file).collect();
    }
    let (words, found) = text_for(engine, question, &Within::default(), FOUND, &cancel).unwrap();
    let related =
        related(&words, &found, assistant::Asked::Question).nearest(question, &passages(&found));
    nearest(&found, related)
        .into_iter()
        .map(|one| one.file)
        .collect()
}

#[derive(Default)]
struct Score {
    precision: Vec<f64>,
    recall: Vec<f64>,
    first: Vec<f64>,
    /// Searches with nothing to find, and how many showed something all the same.
    empty: (usize, usize),
    shown: usize,
    wrong: usize,
    times: Vec<Duration>,
}

fn mean(list: &[f64]) -> f64 {
    list.iter().sum::<f64>() / list.len().max(1) as f64
}

impl Score {
    fn add(&mut self, case: &Case, right: &[Option<bool>]) {
        // `Some(true)` had to be found, `Some(false)` may be there, `None` is wrong.
        let top = &right[..right.len().min(5)];
        self.shown += right.len();
        self.wrong += right.iter().filter(|one| one.is_none()).count();
        if case.wanted.is_empty() {
            self.empty.0 += 1;
            self.empty.1 += usize::from(right.iter().any(Option::is_none));
            return;
        }
        let good = top.iter().flatten().count() as f64;
        self.precision.push(good / top.len().max(1) as f64);
        let found = right
            .iter()
            .take(10)
            .filter(|one| **one == Some(true))
            .count() as f64;
        self.recall
            .push((found / case.wanted.len() as f64).min(1.0));
        let first = right.iter().position(|one| *one == Some(true));
        self.first
            .push(first.map_or(0.0, |at| 1.0 / (at + 1) as f64));
    }

    fn false_rate(&self) -> f64 {
        self.empty.1 as f64 / self.empty.0.max(1) as f64
    }

    fn time(&self, part: f64) -> f64 {
        let mut times = self.times.clone();
        times.sort_unstable();
        times[((times.len() - 1) as f64 * part).round() as usize].as_secs_f64() * 1000.0
    }
}

fn measure(
    engine: &Engine,
    files: &Files,
    cases: &[Case],
    say: bool,
) -> BTreeMap<&'static str, Score> {
    let root = engine.with(|index| index.list_roots()).unwrap()[0]
        .display_path
        .clone();
    let keys: HashMap<String, (&str, &str)> = files
        .all
        .iter()
        .map(|(path, text, key)| (path.clone(), (key.as_str(), text.as_str())))
        .collect();
    let mut scores: BTreeMap<&'static str, Score> = BTreeMap::new();
    for case in cases {
        let query = SearchQuery {
            text: case.text.clone(),
            limit: Some(if case.how == "name" { 10 } else { 50 }),
            ..SearchQuery::default()
        };
        let look = || -> Vec<FileRow> {
            let hits =
                |page: neofile_core::Result<neofile_core::Page<neofile_core::ContentHit>>| {
                    page.map(|page| page.items.into_iter().map(|hit| hit.file).collect())
                        .unwrap_or_default()
                };
            match case.how {
                "name" => {
                    let page = engine.with(|index| index.search_files(&query)).unwrap();
                    // As the file list does when it is empty.
                    if page.items.is_empty() {
                        engine.with(|index| index.close_names(&query)).unwrap()
                    } else {
                        page.items
                    }
                }
                "text" => hits(engine.with(|index| index.search_contents(&query))),
                "sense" => hits(engine.search_meaning(&query)),
                _ => asked(engine, &case.text),
            }
        };
        let started = Instant::now();
        let rows = look();
        let score = scores.entry(case.how).or_default();
        score.times.push(started.elapsed());
        let (mut seen, mut texts, mut names) = (HashSet::new(), HashSet::new(), Vec::new());
        let mut right = Vec::new();
        for row in rows {
            if !seen.insert(row.id) {
                continue;
            }
            let folder = row
                .display_folder
                .strip_prefix(&root)
                .unwrap()
                .replace('\\', "/");
            let path = format!("{}/{}", folder.trim_matches('/'), row.name);
            let (key, text) = keys[&path];
            // The same text once more helps nobody who asks a question.
            let again =
                matches!(case.how, "ask" | "near" | "none" | "sense") && !texts.insert(text);
            // Any one of the copies will do.
            let is = |list: &[String]| {
                list.iter().any(|one| {
                    one == key
                        || !matches!(case.how, "name" | "text")
                            && files
                                .all
                                .iter()
                                .any(|(_, other, name)| name == one && other == text)
                })
            };
            right.push(if again {
                None
            } else if is(&case.wanted) {
                Some(true)
            } else {
                is(&case.may).then_some(false)
            });
            names.push(path);
        }
        score.add(case, &right);
        let missed = !case.wanted.is_empty() && !right.contains(&Some(true));
        if say && (missed || right.iter().take(5).any(Option::is_none)) {
            let marks: String = right
                .iter()
                .map(|one| match one {
                    Some(true) => '+',
                    Some(false) => 'o',
                    None => '-',
                })
                .collect();
            println!(
                "{} {marks:10} {} -> {:?}",
                case.how,
                case.text,
                &names[..names.len().min(5)]
            );
        }
    }
    scores
}

/// What a change must not fall below: P@5, R@10, MRR, and the largest share of searches with nothing to find that
/// still show something. A little below what was measured, so that only a real loss fails.
fn hold(scores: &BTreeMap<&'static str, Score>, floors: &[(&str, f64, f64, f64, f64)]) {
    for &(how, precision, recall, first, wrong) in floors {
        let score = &scores[how];
        if !score.first.is_empty() {
            assert!(mean(&score.precision) >= precision, "{how}: precision");
            assert!(mean(&score.recall) >= recall, "{how}: recall");
            assert!(mean(&score.first) >= first, "{how}: first result");
        }
        assert!(score.false_rate() <= wrong, "{how}: results for nothing");
    }
}

fn print(scores: &BTreeMap<&'static str, Score>) {
    println!("how    searches  P@5   R@10  MRR   false  wrong/shown  P50 ms  P95 ms");
    for (how, score) in scores {
        println!(
            "{how:6} {:8}  {:.3} {:.3} {:.3} {:>2}/{:<3} {:>4}/{:<6} {:7.2} {:7.2}",
            score.times.len(),
            mean(&score.precision),
            mean(&score.recall),
            mean(&score.first),
            score.empty.1,
            score.empty.0,
            score.wrong,
            score.shown,
            score.time(0.5),
            score.time(0.95),
        );
    }
}

/// `cargo test -p neofile quality -- --nocapture` shows the numbers.
#[test]
fn search_quality_without_a_model() {
    let temp = tempfile::tempdir().unwrap();
    let (files, cases) = made_up(false);
    let engine = open(temp.path(), &files, None);
    assert_several(&engine);
    let scores = measure(&engine, &files, &cases, true);
    print(&scores);
    hold(
        &scores,
        &[
            ("ask", 0.85, 0.9, 0.9, 0.34),
            ("name", 0.9, 0.98, 0.98, 0.0),
            ("near", 0.0, 0.0, 0.0, 0.2),
            ("none", 0.0, 0.0, 0.0, 0.45),
            ("text", 1.0, 1.0, 1.0, 0.0),
        ],
    );
}

/// The same with the real model for search by meaning. The vectors take a minute or two, so they are kept in the
/// folder `NEOFILE_QUALITY` for the next run.
#[test]
#[ignore = "needs llama.cpp and a model file"]
fn search_quality_with_a_model() {
    let set = |name| std::env::var_os(name).map(std::path::PathBuf::from);
    let (Some(programs), Some(model), Some(folder)) = (
        set("NEOFILE_AI_APP"),
        set("NEOFILE_AI_MODELS"),
        set("NEOFILE_QUALITY"),
    ) else {
        println!("skipped: NEOFILE_AI_APP, NEOFILE_AI_MODELS and NEOFILE_QUALITY are not set");
        return;
    };
    let ai = super::Ai::beside(Some(&programs.join("neofile")), None, &folder.join("data"));
    if !ai.status().unwrap().models.iter().any(|model| model.here) {
        let chosen = ai.examine(&model).unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&done);
        ai.add(chosen.id, move || {
            told.store(true, std::sync::atomic::Ordering::Relaxed)
        })
        .unwrap();
        until(300, || {
            done.load(std::sync::atomic::Ordering::Relaxed)
                .then_some(())
        });
    }
    let (files, cases) = made_up(true);
    let engine = open(&folder, &files, ai.meaning());
    // The first search starts the model.
    asked(&engine, "How much is the rent?");
    let scores = measure(&engine, &files, &cases, true);
    print(&scores);
    hold(
        &scores,
        &[
            ("ask", 0.72, 0.77, 0.76, 0.34),
            ("name", 0.9, 0.98, 0.98, 0.0),
            ("near", 0.0, 0.0, 0.0, 0.14),
            ("none", 0.0, 0.0, 0.0, 0.35),
            ("sense", 0.45, 0.7, 0.6, 0.38),
            ("text", 1.0, 1.0, 1.0, 0.0),
        ],
    );
}
