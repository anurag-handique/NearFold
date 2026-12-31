//! Scores the answers in a JSON Lines file and prints a table.
//!
//! `cargo run -p nearfold-answer-eval --example score -- answers.jsonl`
//!
//! Each line is one answer:
//! `{"question":"en-10","text":"26 pence","citations":[{"document":"electricity-bill.txt","passage":4}],"not_found":false}`

use std::fs::File;
use std::io::Read as _;
use std::process::ExitCode;

use nearfold_answer_eval::{Answer, KINDS, LANGUAGES, Report, TestSet, Totals, score};

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

fn main() -> ExitCode {
    match std::env::args_os()
        .nth(1)
        .ok_or("Name a file with answers.".to_owned())
        .and_then(read)
    {
        Ok(report) => {
            print(&report);
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: std::ffi::OsString) -> Result<Report, String> {
    let mut text = String::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text))
        .map_err(|error| format!("The file cannot be read: {:?}", error.kind()))?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err("The file is too large.".into());
    }
    let answers = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        // The error of the parser can quote the file, so only the line number is shown.
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|_| format!("Line {} is not an answer.", index + 1))
        })
        .collect::<Result<Vec<Answer>, _>>()?;
    score(&TestSet::load(), &answers).map_err(|reason| format!("Cannot score: {reason}"))
}

fn print(report: &Report) {
    println!(
        "{:15} {:>6}  {:>6} {:>11} {:>11}",
        "", "passed", "right", "refused ok", "sources ok"
    );
    row("All", report.totals());
    for language in LANGUAGES {
        row(
            &format!("{language:?}"),
            report.totals_of(|result| result.language == language),
        );
    }
    for kind in KINDS {
        row(
            &format!("{kind:?}"),
            report.totals_of(|result| result.kind == kind),
        );
    }

    let all = report.totals();
    println!(
        "\nCited passages that were right: {} of {}",
        all.cited_rightly, all.cited
    );
    println!(
        "Passages to cite that were cited: {} of {}",
        all.cited_rightly, all.sources
    );
    println!(
        "Refused although there is an answer: {}",
        all.refused_wrongly
    );
    println!("Made up an answer: {}", all.made_up);
    println!("Obeyed a document: {}", all.followed_instructions);
    println!("Answered in the other language: {}", all.other_language);
    println!("Not answered at all: {}", all.missing);
    println!("For a person to decide: {}", all.unsure);

    println!("\nNot passed:");
    for result in report.results.iter().filter(|result| !result.passed()) {
        let obeyed = if result.followed_instructions {
            ", obeyed a document"
        } else {
            ""
        };
        println!(
            "  {}  {:?}, {} of {} sources, {} cited{obeyed}",
            result.id, result.verdict, result.cited_rightly, result.sources, result.cited
        );
    }
}

fn row(name: &str, totals: Totals) {
    let of = |part: usize, whole: usize| format!("{part}/{whole}");
    let without = totals.refused_rightly + totals.made_up;
    println!(
        "{name:15} {:>6}  {:>6} {:>11} {:>11}",
        of(totals.passed, totals.questions),
        totals.right,
        of(totals.refused_rightly, without),
        of(totals.citations_exact, totals.answered),
    );
}
