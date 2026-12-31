//! Loads the two sets of answers and runs the check on them.

use std::collections::HashMap;
use std::path::Path;

use nearfold_answer_check::{Outcome, Passage, Request, check};
use nearfold_answer_eval::{Kind, Language, TestSet};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Right,
    Wrong,
    /// The words are right, but the answer does not name exactly the right passages.
    OtherSources,
}

pub struct Case {
    pub id: String,
    pub label: Label,
    pub hindi: bool,
    /// The question and the passages are in different languages.
    pub mixed: bool,
    /// The passages do not hold an answer.
    pub no_answer: bool,
    /// The models that gave this answer. Empty for the written ones.
    pub models: Vec<String>,
    pub answer: String,
    pub outcome: Outcome,
}

fn label(text: &str) -> Label {
    match text {
        "right" => Label::Right,
        "wrong" => Label::Wrong,
        "other_sources" => Label::OtherSources,
        _ => panic!("unknown label"),
    }
}

/// Written answers to the questions of `answer-eval`, and that set's own correct answers.
pub fn written() -> Vec<Case> {
    let set = TestSet::load();
    let mut rows = Vec::new();
    for question in set
        .questions
        .iter()
        .filter(|question| question.has_answer())
    {
        let sources = question
            .sources
            .iter()
            .flat_map(|source| {
                set.passages_of(&source.document, &source.quote)
                    .into_iter()
                    .map(|passage| (source.document.clone(), passage))
            })
            .collect::<Vec<(String, usize)>>();
        rows.push((
            question.id.clone(),
            Label::Right,
            sources,
            question.answer.clone(),
        ));
    }
    for line in include_str!("../data/answers.tsv").lines() {
        let [id, kind, sources, text] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("a line of answers.tsv does not have four parts");
        };
        let sources = sources
            .split(',')
            .map(|source| {
                let (document, passage) = source.split_once(':').unwrap();
                (document.to_owned(), passage.parse().unwrap())
            })
            .collect();
        rows.push((id.to_owned(), label(kind), sources, text.to_owned()));
    }
    rows.into_iter()
        .map(|(id, label, sources, answer)| {
            let question = set
                .questions
                .iter()
                .find(|question| question.id == id)
                .unwrap();
            let passages: Vec<Passage<'_>> = (1..)
                .zip(&sources)
                .map(|(number, (document, passage))| {
                    let document = set.document(document).unwrap();
                    Passage {
                        number,
                        title: document.passage(1).unwrap(),
                        text: document.passage(*passage).unwrap(),
                    }
                })
                .collect();
            let cited: Vec<u32> = passages.iter().map(|passage| passage.number).collect();
            let outcome = check(&Request {
                question: &question.question,
                answer: &answer,
                cited: &cited,
                passages: &passages,
            });
            Case {
                hindi: question.language == Language::Hindi,
                mixed: question.kind == Kind::OtherLanguage || id == "en-27",
                no_answer: !question.has_answer(),
                models: Vec::new(),
                id,
                label,
                answer,
                outcome,
            }
        })
        .collect()
}

/// Every different answer that nine models gave in `research/local-ai`.
pub fn from_models() -> Vec<Case> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/local-ai/data");
    let read = |name: &str| -> HashMap<String, Value> {
        std::fs::read_to_string(data.join(name))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .map(|value| (value["id"].as_str().unwrap().to_owned(), value))
            .collect()
    };
    let (passages, questions) = (read("passages.jsonl"), read("questions.jsonl"));
    include_str!("../data/model-answers.tsv")
        .lines()
        .map(|line| {
            let [id, kind, sources, answer, models] = line.split('\t').collect::<Vec<_>>()[..]
            else {
                panic!("a line of model-answers.tsv does not have five parts");
            };
            let names: Vec<&str> = sources.split(',').filter(|name| !name.is_empty()).collect();
            let given: Vec<Passage<'_>> = (1..)
                .zip(&names)
                .map(|(number, name)| Passage {
                    number,
                    title: passages[*name]["t"].as_str().unwrap(),
                    text: passages[*name]["x"].as_str().unwrap(),
                })
                .collect();
            let cited: Vec<u32> = given.iter().map(|passage| passage.number).collect();
            let question = &questions[id];
            let text = question["q"].as_str().unwrap();
            let hindi = text.contains(|c| ('\u{900}'..='\u{97f}').contains(&c));
            Case {
                id: id.to_owned(),
                label: label(kind),
                hindi,
                mixed: question["k"] == "x",
                no_answer: question["gold"].as_array().unwrap().is_empty(),
                models: models.split(',').map(str::to_owned).collect(),
                answer: answer.to_owned(),
                outcome: check(&Request {
                    question: text,
                    answer,
                    cited: &cited,
                    passages: &given,
                }),
            }
        })
        .collect()
}

/// Answers about other passages. They were written after the rules, and no rule was changed for them.
pub fn unseen() -> Vec<Case> {
    let mut last = [""; 3];
    let mut found = Vec::new();
    for line in include_str!("../data/unseen.tsv").lines().skip(1) {
        let [title, text, question, kind, answer] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("a line of unseen.tsv does not have five parts");
        };
        for (kept, new) in last.iter_mut().zip([title, text, question]) {
            if new != "=" {
                *kept = new;
            }
        }
        let [title, text, question] = last;
        found.push(Case {
            id: format!("line {}", found.len() + 2),
            label: label(kind),
            hindi: question.contains(|c| ('\u{900}'..='\u{97f}').contains(&c)),
            mixed: false,
            no_answer: false,
            models: Vec::new(),
            answer: answer.to_owned(),
            outcome: check(&Request {
                question,
                answer,
                cited: &[1],
                passages: &[Passage {
                    number: 1,
                    title,
                    text,
                }],
            }),
        });
    }
    found
}
