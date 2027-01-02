//! Asks a real model the questions of `answer-eval`, as the app does, and scores what would be shown.
//!
//! `cargo run --release -p neofile-assistant --example real_model -- <neofile-model-host> <llama-server> <model.gguf>`
//!
//! It takes minutes. Each line shows what the model wrote, and why it was held back if it was. Numbers of
//! questions as a fourth word, such as `en-01,en-14`, ask only those. With `NEOFILE_LONG` set, every
//! passage is filled up with text that says nothing to 2,600 letters, the average in a real index, which shows what
//! cutting them down does.
//!
//! `NEOFILE_CUT=whole` reads each document as the app does, in passages of up to 4,096 bytes. `NEOFILE_CUT=pieces` then
//! cuts those into pieces, as the app does since version 16 of the index. Without it, each paragraph is a passage.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use neofile_answer_eval::{Answer as Scored, Citation, TestSet, score};
use neofile_assistant::{Model, Passage, Preferences, Reply, ask, search_query};
use neofile_model_runner::{Answer, Failure, Limits, Programs, Question, Runner};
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
        host: path("neofile-model-host"),
        server: path("llama-server"),
    };
    let runner = Runner::new(programs, path("the model"), Limits::default());
    let only = words.next().unwrap_or_default();
    let wanted = |id: &str| only.is_empty() || only.split(',').any(|one| one == id);
    let mut model = Kept(runner, Vec::new());
    let go = AtomicBool::new(false);

    let long = std::env::var_os("NEOFILE_LONG").is_some();
    let cut = std::env::var("NEOFILE_CUT").unwrap_or_default();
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
        let own: Vec<String> = document
            .passages()
            .map(|own| if long { filled(own) } else { own.to_owned() })
            .collect();
        let texts = match cut.as_str() {
            "" => own.into_iter().map(|text| (None, text)).collect(),
            how => read(document.name, &own.join("\n\n"), how == "pieces"),
        };
        for (heading, text) in texts {
            let title = match heading {
                Some(heading) if heading != title => format!("{title}: {heading}"),
                _ => title.to_owned(),
            };
            index
                .execute(
                    "INSERT INTO passages (text, title, file) VALUES (?1, ?2, ?3)",
                    (text, title, file),
                )
                .unwrap();
            places.push(document.name);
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
                // The paragraphs of the document that the quoted words are in.
                let cited = |source: &neofile_assistant::Source| {
                    let document = places[usize::try_from(source.id).unwrap() - 1];
                    let found = set.passages_of(document, &source.quote);
                    found.into_iter().map(|passage| Citation {
                        document: document.to_owned(),
                        passage,
                    })
                };
                scored.citations = answer.sources.iter().flat_map(cited).collect();
                println!("  shown");
            }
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

/// The passages of a document as the app reads them, or the pieces it cuts them into, each with its heading.
fn read(name: &str, text: &str, in_pieces: bool) -> Vec<(Option<String>, String)> {
    use neofile_extract_office::{Kind, Place, extract};
    let kind = if name.ends_with(".md") {
        Kind::Markdown
    } else {
        Kind::Text
    };
    let mut passages: Vec<(Option<String>, String)> = Vec::new();
    extract(
        std::io::Cursor::new(text.as_bytes()),
        kind,
        &neofile_extract_office::Limits::default(),
        &|| false,
        &mut |part| {
            let heading = match part.place {
                Place::Heading { heading, .. } => heading.clone(),
                _ => None,
            };
            passages.push((heading, part.text.to_owned()));
        },
    )
    .unwrap();
    if !in_pieces {
        return passages.into_iter().map(|(_, text)| (None, text)).collect();
    }
    let given: Vec<neofile_pieces::Passage> = (1..)
        .zip(&passages)
        .map(|(id, (heading, text))| neofile_pieces::Passage {
            id,
            kind: neofile_pieces::Kind::Lines,
            number: Some(1),
            label: heading.as_deref(),
            inside: None,
            text,
        })
        .collect();
    neofile_pieces::pieces(&given)
        .into_iter()
        .map(|piece| (piece.heading, piece.text))
        .collect()
}

/// The text in the middle of a page of sentences that answer nothing, in the same language.
fn filled(text: &str) -> String {
    const SENTENCES: [&str; 6] = [
        "This paragraph is here to make the page as long as an ordinary one.",
        "Nothing in it belongs to the subject of the text around it.",
        "The layout of the page was kept simple so that it prints well.",
        "Readers can skip these lines without missing anything.",
        "The same wording is used on several pages of the collection.",
        "Spare lines were added above and below the main part.",
    ];
    const HINDI: [&str; 4] = [
        "यह अनुच्छेद केवल पन्ने को सामान्य लंबाई देने के लिए है।",
        "इसमें लिखी बातों का बाकी विषय से कोई संबंध नहीं है।",
        "पढ़ने वाले इन पंक्तियों को छोड़ सकते हैं।",
        "यही वाक्य संग्रह के कई पन्नों पर मिलते हैं।",
    ];
    let is_hindi = text.contains(|c| matches!(c, '\u{900}'..='\u{97f}'));
    let sentences: &[&str] = if is_hindi { &HINDI } else { &SENTENCES };
    let missing = 2_600_usize.saturating_sub(text.len()) / 2;
    let mut lines = String::new();
    for sentence in sentences.iter().cycle() {
        if lines.len() + sentence.len() > missing {
            break;
        }
        lines += sentence;
        lines.push(' ');
    }
    format!("{}\n\n{text}\n\n{}", lines.trim_end(), lines.trim_end())
}
