//! Asks a real model the questions of `answer-eval`, as the app does, and scores what would be shown.
//!
//! `cargo run --release -p nearfold-assistant --example real_model -- <nearfold-model-host> <llama-server> <model.gguf>`
//!
//! It takes minutes. Each line shows what the model wrote, and why it was held back if it was. Numbers of
//! questions as a fourth word, such as `en-01,en-14`, ask only those.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use nearfold_answer_eval::{Answer as Scored, Citation, TestSet, score};
use nearfold_assistant::{Model, Passage, Preferences, Reply, ask, search_query};
use nearfold_model_runner::{Answer, Failure, Limits, Programs, Question, Runner};
use rusqlite::Connection;

/// Keeps what the model wrote.
struct Kept(Runner, Vec<String>);

impl Model for Kept {
    fn answer(&mut self, prompt: &Question, cancel: &AtomicBool) -> Result<Answer, Failure> {
        let answer = self.0.ask(prompt, cancel, |_| {})?;
        self.1.push(answer.text.clone());
        Ok(answer)
    }
}

fn main() {
    let mut words = std::env::args().skip(1);
    let mut path =
        |what: &str| PathBuf::from(words.next().unwrap_or_else(|| panic!("name {what}")));
    let programs = Programs {
        host: path("nearfold-model-host"),
        server: path("llama-server"),
    };
    let runner = Runner::new(programs, path("the model"), Limits::default());
    let only = words.next().unwrap_or_default();
    let wanted = |id: &str| only.is_empty() || only.split(',').any(|one| one == id);
    let mut model = Kept(runner, Vec::new());
    let go = AtomicBool::new(false);

    let set = TestSet::load();
    let index = Connection::open_in_memory().unwrap();
    index
        .execute_batch(
            "CREATE VIRTUAL TABLE passages USING fts5(text, title UNINDEXED, file UNINDEXED)",
        )
        .unwrap();
    let mut places = Vec::new();
    for (file, document) in (1_i64..).zip(&set.documents) {
        let title = document
            .text
            .lines()
            .next()
            .unwrap_or("")
            .trim_start_matches("# ");
        for (at, text) in (1..).zip(document.passages()) {
            index
                .execute(
                    "INSERT INTO passages (text, title, file) VALUES (?1, ?2, ?3)",
                    (text, title, file),
                )
                .unwrap();
            places.push(Citation {
                document: document.name.to_owned(),
                passage: at,
            });
        }
    }

    let started = Instant::now();
    let mut answers = Vec::new();
    for question in set.questions.iter().filter(|question| wanted(&question.id)) {
        let found: Vec<Passage> = search_query(&question.question).map_or_else(Vec::new, |query| {
            index
                .prepare("SELECT rowid, file, title, text FROM passages WHERE passages MATCH ?1 ORDER BY rank LIMIT 20")
                .unwrap()
                .query_map([query], |row| {
                    Ok(Passage {
                        id: row.get(0)?,
                        file: row.get(1)?,
                        title: row.get(2)?,
                        text: row.get(3)?,
                    })
                })
                .unwrap()
                .map(Result::unwrap)
                .collect()
        });
        model.1.clear();
        let reply = ask(
            &mut model,
            &question.question,
            &found,
            &Preferences::default(),
            &go,
        )
        .unwrap();
        let mut scored = Scored {
            question: question.id.clone(),
            text: String::new(),
            citations: Vec::new(),
            not_found: true,
        };
        println!(
            "{} {}\n  wanted: {}",
            question.id, question.question, question.answer
        );
        for text in &model.1 {
            println!("  model:  {text}");
        }
        match reply {
            Reply::Answer(answer) => {
                let parts: Vec<&str> = answer
                    .statements
                    .iter()
                    .map(|part| part.text.as_str())
                    .collect();
                scored.text = parts.join(" ");
                scored.not_found = false;
                let place = |id: i64| places[usize::try_from(id).unwrap() - 1].clone();
                scored.citations = answer
                    .sources
                    .iter()
                    .map(|source| place(source.id))
                    .collect();
                println!("  shown");
            }
            Reply::General(text) => println!("  general: {text}"),
            Reply::NotEnough { why, .. } => println!("  held back: {}", why.code()),
        }
        answers.push(scored);
    }
    let report = score(&set, &answers).unwrap();
    for result in report.results.iter().filter(|result| wanted(&result.id)) {
        println!("{} {:?}", result.id, result.verdict);
    }
    println!("{:#?}\n{:.0?}", report.totals(), started.elapsed());
}
