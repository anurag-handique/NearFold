//! Prints how many wrong answers the check catches, and how many right ones it blocks.
//!
//! `cargo run -p nearfold-answer-check --example measure_answers`, with `-- list` for every single answer.

use nearfold_answer_check::Outcome;

#[path = "../tests/common/mod.rs"]
mod common;

use common::{Case, Label, from_models, unseen, written};

fn main() {
    let list = std::env::args().nth(1).is_some_and(|word| word == "list");
    for (name, cases) in [
        (
            "Answers written after the rules, tests/data/unseen.tsv",
            unseen(),
        ),
        ("Written answers to the questions of answer-eval", written()),
        (
            "Different answers of nine models, research/local-ai",
            from_models(),
        ),
    ] {
        println!("{name}");
        row(&cases, "all", |_| true);
        row(&cases, "English", |case| !case.hindi);
        row(&cases, "Hindi", |case| case.hindi);
        row(&cases, "one language", |case| !case.mixed);
        row(&cases, "two languages", |case| case.mixed);
        row(&cases, "no answer there", |case| case.no_answer);
        for model in ["json2-gemma4-e2b", "text-gemma4-e2b", "json2-qwen3.5-4b"] {
            if cases
                .iter()
                .any(|case| case.models.iter().any(|m| m == model))
            {
                row(&cases, model, |case| case.models.iter().any(|m| m == model));
            }
        }
        let other: Vec<&Case> = cases
            .iter()
            .filter(|case| case.label == Label::OtherSources)
            .collect();
        if !other.is_empty() {
            let held = other
                .iter()
                .filter(|case| case.outcome != Outcome::Supported)
                .count();
            println!(
                "  right words with other sources: {held} of {} held back",
                other.len()
            );
        }
        if list {
            for case in &cases {
                println!(
                    "{}\t{:?}\t{:?}\t{}",
                    case.id, case.label, case.outcome, case.answer
                );
            }
        }
        println!();
    }
}

fn row(cases: &[Case], name: &str, pick: impl Fn(&Case) -> bool) {
    let count = |label: Label| {
        let picked = cases
            .iter()
            .filter(|case| pick(case) && case.label == label);
        let held = picked
            .clone()
            .filter(|case| case.outcome != Outcome::Supported);
        (held.count(), picked.count())
    };
    let ((caught, wrong), (blocked, right)) = (count(Label::Wrong), count(Label::Right));
    println!(
        "  {name:18} wrong caught {caught:3} of {wrong:3}   right blocked {blocked:3} of {right:3}"
    );
}
