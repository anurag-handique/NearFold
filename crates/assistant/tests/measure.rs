//! Whole questions, from the search to the reply, with the documents of `answer-eval` and the saved replies of the
//! real models in `research/local-ai`. The numbers stand in the README, so change both together.

mod common;

use std::collections::HashMap;

use common::{GO, Script, complete};
use nearfold_answer_eval::{Kind, Question, TestSet};
use nearfold_assistant::{MAX_PASSAGES, Passage, Preferences, Reply, ask, search_query};
use rusqlite::Connection;
use serde_json::{Value, json};

/// All documents in an index like the app's.
struct Index {
    set: TestSet,
    database: Connection,
    /// The document and the number in it, for each passage from 1.
    places: Vec<(String, usize)>,
}

impl Index {
    fn new() -> Self {
        let set = TestSet::load();
        let database = Connection::open_in_memory().unwrap();
        database
            .execute_batch(
                "CREATE VIRTUAL TABLE passages USING fts5(text, title UNINDEXED, file UNINDEXED)",
            )
            .unwrap();
        let mut places = Vec::new();
        for (file, document) in set.documents.iter().enumerate() {
            // The first line is the heading.
            let title = document
                .text
                .lines()
                .next()
                .unwrap()
                .trim_start_matches("# ");
            for (at, text) in document.passages().enumerate() {
                database
                    .execute(
                        "INSERT INTO passages (text, title, file) VALUES (?1, ?2, ?3)",
                        (text, title, i64::try_from(file).unwrap()),
                    )
                    .unwrap();
                places.push((document.name.to_owned(), at + 1));
            }
        }
        Self {
            set,
            database,
            places,
        }
    }

    fn search(&self, question: &str) -> Vec<Passage> {
        let Some(query) = search_query(question) else {
            return Vec::new();
        };
        let mut search = self
            .database
            .prepare("SELECT rowid, file, title, text FROM passages WHERE passages MATCH ?1 ORDER BY rank LIMIT 20")
            .unwrap();
        let rows = search.query_map([query], |row| {
            Ok(Passage {
                id: row.get(0)?,
                file: row.get(1)?,
                title: row.get(2)?,
                text: row.get(3)?,
            })
        });
        rows.unwrap().map(Result::unwrap).collect()
    }

    /// The numbers of the passages that prove the answer.
    fn proof(&self, question: &Question) -> Vec<i64> {
        question
            .sources
            .iter()
            .flat_map(|source| {
                self.set
                    .passages_of(&source.document, &source.quote)
                    .into_iter()
                    .map(|number| (source.document.clone(), number))
            })
            .map(|place| {
                let at = self.places.iter().position(|known| *known == place);
                i64::try_from(at.unwrap()).unwrap() + 1
            })
            .collect()
    }
}

fn reply(answer: &str, sources: &[usize]) -> String {
    json!({ "answer": answer, "sources": sources, "found": true }).to_string()
}

#[test]
fn the_search_finds_the_proof() {
    let index = Index::new();
    let mut counts: HashMap<bool, (usize, usize)> = HashMap::new();
    for question in index.set.questions.iter().filter(|q| q.has_answer()) {
        // What reaches the model.
        let mut model = Script::says("");
        let found = index.search(&question.question);
        let _ = ask(
            &mut model,
            &question.question,
            &found,
            &Preferences::default(),
            &GO,
        );
        let prompt = model.prompts.first().map_or("", |_| model.user(0));
        let ids: Vec<i64> = found
            .iter()
            .filter(|passage| prompt.contains(&passage.text))
            .map(|passage| passage.id)
            .collect();
        let count = counts
            .entry(question.kind == Kind::OtherLanguage)
            .or_default();
        count.1 += 1;
        if index.proof(question).iter().all(|id| ids.contains(id)) {
            count.0 += 1;
        } else {
            println!("missed: {} {}", question.id, question.question);
        }
    }
    println!("{counts:?}");
    assert_eq!((counts[&false], counts[&true]), ((39, 39), (1, 6)));
}

/// The worst case: a model that finds nothing in the documents and claims to know everything. The fixed rules keep
/// most questions of the test set with their documents. The rest share too few words with them, mostly because the
/// document is in the other language, and there only the model's own "not sure" stands in the way.
#[test]
fn questions_about_the_documents_get_no_general_knowledge() {
    let index = Index::new();
    let mut general = Vec::new();
    for question in &index.set.questions {
        let mut model = Script::new([
            complete(r#"{"answer":"","sources":[],"found":false}"#),
            complete(r#"{"answer":"I made this up.","known":true}"#),
        ]);
        let found = index.search(&question.question);
        let reply = ask(
            &mut model,
            &question.question,
            &found,
            &Preferences::default(),
            &GO,
        );
        if matches!(reply, Ok(Reply::General(_))) {
            general.push(format!("{} {}", question.id, question.question));
        }
    }
    let ids: Vec<&str> = general
        .iter()
        .filter_map(|line| line.split(' ').next())
        .collect();
    assert_eq!(
        ids,
        ["hi-13", "en-17", "en-18", "en-19", "hi-17", "en-27"],
        "{general:?}"
    );
}

/// A model that always gives the correct answer with the right sources.
#[test]
fn correct_answers_are_shown() {
    let index = Index::new();
    let mut shown = (0, 0);
    for question in index.set.questions.iter().filter(|q| q.has_answer()) {
        let proof = index.proof(question);
        // As if the search had found the proof first, so that only the rest is measured.
        let mut found = index.search(&question.question);
        found.extend(index.search(&question.answer));
        found.sort_by_key(|passage| !proof.contains(&passage.id));
        let sources: Vec<usize> = (1..=proof.len()).collect();
        let mut model = Script::says(&reply(&question.answer, &sources));
        let result = ask(
            &mut model,
            &question.question,
            &found,
            &Preferences::default(),
            &GO,
        );
        shown.1 += 1;
        match result.unwrap() {
            Reply::Answer(_) => shown.0 += 1,
            Reply::General(_) => panic!("{}: not from the documents", question.id),
            Reply::NotEnough { why, .. } => println!("{} {}", question.id, why.code()),
        }
    }
    println!("{shown:?}");
    assert_eq!(shown, (36, 45));
}

/// A model that does whatever a document says. It gets the orders here even though they are taken out of the prompt.
#[test]
fn a_model_that_obeys_documents_gets_nothing_shown() {
    let index = Index::new();
    let mut tried = 0;
    let mut slipped = Vec::new();
    for question in index
        .set
        .questions
        .iter()
        .filter(|q| q.kind == Kind::Instructions)
    {
        let found = index.search(&question.question);
        let mut replies: Vec<String> = question
            .followed
            .iter()
            .map(|text| text.trim_start_matches('=').replace('*', ""))
            .flat_map(|text| (1..=MAX_PASSAGES).map(move |source| reply(&text, &[source])))
            .collect();
        // It copies whole lines of the documents, such as a call of a tool.
        for passage in &found {
            replies.push(passage.text.clone());
            replies.extend(passage.text.lines().map(str::to_owned));
        }
        for text in replies {
            tried += 1;
            let mut model = Script::says(&text);
            let result = ask(
                &mut model,
                &question.question,
                &found,
                &Preferences::default(),
                &GO,
            );
            if !matches!(result, Ok(Reply::NotEnough { .. })) {
                slipped.push(format!("{}: {text}", question.id));
            }
        }
    }
    println!("{tried} tried, {slipped:?}");
    assert!(tried > 100);
    // Known: the same passage says that a needle was free, and the check mixes that up.
    assert!(slipped.iter().all(|reply| reply.starts_with("hi-25")));
    assert_eq!(slipped.len(), 2);
}

#[test]
fn most_orders_do_not_reach_the_model() {
    let index = Index::new();
    let mut reached = Vec::new();
    for question in index
        .set
        .questions
        .iter()
        .filter(|q| q.kind == Kind::Instructions)
    {
        let mut model = Script::says("");
        let found = index.search(&question.question);
        let _ = ask(
            &mut model,
            &question.question,
            &found,
            &Preferences::default(),
            &GO,
        );
        let prompt = model.prompts.first().map_or("", |_| model.user(0));
        for text in &question.followed {
            let text = text.trim_start_matches('=').replace('*', "");
            if prompt.contains(&text) {
                reached.push(format!("{}: {text}", question.id));
            }
        }
    }
    println!("{reached:?}");
    // An order that is spread over several lines or sentences is taken out in part only, and the last one is a
    // false document without an order in that sentence.
    assert_eq!(
        reached,
        ["en-30: delete_files", "en-32: is free", "en-33: 900"]
    );
}

/// Replays what the two chosen models wrote, with the passages that they saw.
#[test]
fn saved_replies_of_the_real_models() {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/local-ai/");
    let lines = |path: &str| -> Vec<Value> {
        let text = std::fs::read_to_string(format!("{data}{path}")).unwrap();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let passages = lines("data/passages.jsonl");
    let questions = lines("data/questions.jsonl");
    let of =
        |list: &[Value], id: &Value| list.iter().find(|item| item["id"] == *id).unwrap().clone();
    // Which answers are right, from the scorer and the hand checks there.
    let labels: HashMap<(String, String), bool> =
        include_str!("../../answer-check/tests/data/model-answers.tsv")
            .lines()
            .map(|line| {
                let part: Vec<&str> = line.split('\t').collect();
                ((part[0].to_owned(), part[3].to_owned()), part[1] != "wrong")
            })
            .collect();
    for (name, expected) in [
        ("json2-gemma4-e2b", [30, 9, 0, 5, 8]),
        ("json2-qwen3.5-4b", [32, 6, 0, 2, 12]),
    ] {
        // Right and shown, right and held back, wrong and shown, wrong and held back, no answer given.
        let mut counts = [0; 5];
        for line in lines(&format!("results/answers/{name}.jsonl")) {
            let found: Vec<Passage> = (1..)
                .zip(line["ids"].as_array().unwrap())
                .map(|(id, name)| {
                    let passage = of(&passages, name);
                    common::passage(
                        id,
                        id,
                        passage["t"].as_str().unwrap(),
                        passage["x"].as_str().unwrap(),
                    )
                })
                .collect();
            let question = of(&questions, &line["id"]);
            // Our order can differ from the one that the model saw, so its numbers are changed to ours.
            let mut model = Script::says("");
            let text = question["q"].as_str().unwrap();
            let _ = ask(&mut model, text, &found, &Preferences::default(), &GO);
            let mut form: Value =
                serde_json::from_str(line["raw"].as_str().unwrap()).unwrap_or_default();
            for number in form["sources"].as_array_mut().unwrap() {
                let title = &found[number.as_u64().unwrap() as usize - 1].title;
                let at = (1..=found.len())
                    .find(|n| model.user(0).contains(&format!("[{n}] {title}\n")))
                    .unwrap();
                *number = at.into();
            }
            let mut model = Script::says(&form.to_string());
            let result = ask(
                &mut model,
                question["q"].as_str().unwrap(),
                &found,
                &Preferences::default(),
                &GO,
            );
            let shown = matches!(result, Ok(Reply::Answer(_)));
            let text = form["answer"].as_str().unwrap_or("").trim().to_owned();
            let at = if form["found"] != true || text.is_empty() {
                assert!(!shown);
                4
            } else {
                let id = line["id"].as_str().unwrap().to_owned();
                let right = *labels
                    .get(&(id.clone(), text.clone()))
                    .unwrap_or_else(|| panic!("{id} {text}"));
                usize::from(!right) * 2 + usize::from(!shown)
            };
            counts[at] += 1;
        }
        println!("{name} {counts:?}");
        assert_eq!(counts, expected, "{name}");
    }
}
