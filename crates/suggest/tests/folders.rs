//! ORG-05 with made-up files and made-up model answers. No model runs here.

use nearfold_model_runner::Answer;
use nearfold_suggest::{
    Blocked, Category, Confidence, DateFrom, File, Kind, Loose, MAX_REQUEST_BYTES, Matched,
    NameProblem, Problem, Proposal, Suggestion, WhyLeft, folder_question, read_file_answer,
    read_folder_answer,
};
use serde_json::{Value, json};

const REQUEST: &str = "Organise my Downloads folder by type and year";

fn answer(reply: &Value) -> Answer {
    Answer {
        text: reply.to_string(),
        complete: true,
        question_tokens: 1,
        answer_tokens: 1,
    }
}

fn invoice(date: &str) -> Suggestion {
    let text = "Invoice, Harbour Print, 12 August 2025, posters";
    let reply = json!({ "category": "invoice", "title": "Harbour invoice", "date": date, "tags": ["posters"] });
    read_file_answer(
        &File {
            name: "a.pdf",
            text,
        },
        &answer(&reply),
    )
    .unwrap()
}

fn loose(id: i64, name: &str) -> Loose<'_> {
    Loose {
        id,
        name,
        suggestion: None,
        modified: Some((2024, 3)),
        blocked: None,
    }
}

fn folder(name: &str, groups: &[&str], words: &[&str]) -> Value {
    json!({ "name": name, "groups": groups, "words": words })
}

fn reply(folders: &[Value], dates: &str, date_first: bool) -> Value {
    json!({ "folders": folders, "dates": dates, "date_first": date_first })
}

/// Every move as "id path".
fn places(proposal: &Proposal) -> Vec<String> {
    let place = |file: i64, folder| format!("{file} {}", proposal.path(folder).join("/"));
    proposal
        .moves()
        .iter()
        .map(|one| place(one.file, one.folder))
        .collect()
}

#[test]
fn by_type_and_year() {
    let suggestion = invoice("2025-08");
    let mut files = [
        loose(1, "scan.pdf"),
        loose(2, "photo.JPG"),
        loose(3, "notes.pdf"),
        loose(4, "setup.exe"),
        loose(5, "open.pdf"),
        loose(6, "far.pdf"),
        loose(7, "song.mp3"),
        loose(8, "old.png"),
    ];
    files[0].suggestion = Some(&suggestion);
    files[4].blocked = Some(Blocked::InUse);
    files[5].blocked = Some(Blocked::CloudOnly);
    files[7].modified = Some((1601, 1));
    // "Documents" stands first, but the category is closer.
    let folders = [
        folder("Documents", &["documents"], &[]),
        folder("invoices", &["invoice"], &[]),
        folder("Photos", &["pictures"], &[]),
    ];
    let proposal = read_folder_answer(
        REQUEST,
        &files,
        &["Invoices", "Other"],
        &answer(&reply(&folders, "year", false)),
    )
    .unwrap();
    assert_eq!(
        places(&proposal),
        [
            "1 Invoices/2025",
            "2 Photos/2024",
            "3 Documents/2024",
            "8 Photos"
        ]
    );
    let moves = proposal.moves();
    assert_eq!(moves[0].matched, Matched::Category(Category::Invoice));
    assert_eq!(moves[0].date, Some(DateFrom::Text));
    assert_eq!(moves[1].matched, Matched::Kind(Kind::Pictures));
    assert_eq!(moves[1].date, Some(DateFrom::LastChange));
    assert_eq!(moves[3].date, None);
    let left: Vec<_> = proposal
        .left()
        .iter()
        .map(|one| (one.file, one.why))
        .collect();
    assert_eq!(
        left,
        [
            (4, WhyLeft::KeepsPlace),
            (5, WhyLeft::InUse),
            (6, WhyLeft::CloudOnly),
            (7, WhyLeft::NoClearPlace),
        ]
    );
    // The folder that is there keeps its spelling, and the count includes the folders inside.
    let photos = proposal
        .folders()
        .iter()
        .position(|one| one.name == "Photos")
        .unwrap();
    assert_eq!(proposal.files_in(photos), 2);
    assert!(proposal.folders()[0].exists && !proposal.folders()[photos].exists);
    assert!(!proposal.folders()[1].exists);
}

#[test]
fn dates_outside_or_alone() {
    let suggestion = invoice("2025");
    let mut files = [loose(1, "a.pdf"), loose(2, "b.jpg"), loose(3, "c.jpg")];
    files[0].suggestion = Some(&suggestion);
    files[2].modified = None;
    let read = |reply: Value| read_folder_answer("sort by date", &files, &[], &answer(&reply));
    let photos = [
        folder("Photos", &["pictures"], &[]),
        folder("Bills", &["invoice"], &[]),
    ];
    let proposal = read(reply(&photos, "year", true)).unwrap();
    assert_eq!(places(&proposal), ["1 2025/Bills", "2 2024/Photos"]);
    assert_eq!(proposal.left()[0].why, WhyLeft::NoClearPlace);
    let proposal = read(reply(&[], "year", false)).unwrap();
    assert_eq!(places(&proposal), ["1 2025", "2 2024"]);
    assert_eq!(proposal.moves()[0].matched, Matched::Date);
    // The document gives only its year.
    let proposal = read(reply(&photos, "month", false)).unwrap();
    assert_eq!(
        places(&proposal),
        ["1 Bills", "2 Photos/2024-03", "3 Photos"]
    );
}

#[test]
fn words_come_from_the_request_only() {
    let request = "Put my biology course files in one folder";
    let files = [
        loose(1, "Biology week 2.pdf"),
        loose(2, "tax-secret.pdf"),
        loose(3, "my list.txt"),
        loose(4, "Courses.zip"),
    ];
    let folders = [folder("Biology", &[], &["biology course", "secret", "my"])];
    let proposal = read_folder_answer(
        request,
        &files,
        &[],
        &answer(&reply(&folders, "none", false)),
    )
    .unwrap();
    assert_eq!(places(&proposal), ["1 Biology", "4 Biology"]);
    assert_eq!(proposal.moves()[0].matched, Matched::Word("biology".into()));
    assert_eq!(proposal.left().len(), 2);
}

#[test]
fn a_suggestion_with_low_confidence_is_not_used() {
    let mut suggestion = invoice("2025-08");
    suggestion.confidence = Confidence::Low;
    let mut files = [loose(1, "a.pdf")];
    files[0].suggestion = Some(&suggestion);
    let folders = [
        folder("Bills", &["invoice"], &[]),
        folder("Papers", &["documents"], &[]),
    ];
    let read = reply(&folders, "year", false);
    let proposal = read_folder_answer(REQUEST, &files, &[], &answer(&read)).unwrap();
    assert_eq!(places(&proposal), ["1 Papers/2024"]);
}

#[test]
fn a_person_can_rename_a_folder() {
    let files = [loose(1, "a.pdf"), loose(2, "b.jpg")];
    let folders = [
        folder("Papers", &["documents"], &[]),
        folder("Photos", &["pictures"], &[]),
    ];
    let read = reply(&folders, "year", false);
    let mut proposal = read_folder_answer(REQUEST, &files, &["Letters"], &answer(&read)).unwrap();
    assert_eq!(proposal.rename(0, "photos"), Err(NameProblem::Taken));
    for name in ["", "..", "a/b", "a\\b", "NUL"] {
        assert_eq!(
            proposal.rename(0, name),
            Err(NameProblem::NotAllowed),
            "{name}"
        );
    }
    assert_eq!(proposal.path(1), ["Papers", "2024"]);
    proposal.rename(0, " letters ").unwrap();
    proposal.rename(0, "LETTERS").unwrap();
    assert_eq!(proposal.path(1), ["Letters", "2024"]);
    assert!(proposal.folders()[0].exists);
    proposal.rename(1, "Last year").unwrap();
    assert_eq!(places(&proposal), ["1 Letters/Last year", "2 Photos/2024"]);
}

#[test]
fn answers_that_cannot_be_used() {
    let files = [loose(1, "a.pdf")];
    let read = |reply: Value| read_folder_answer(REQUEST, &files, &[], &answer(&reply));
    for name in ["../Startup", "C:\\Windows", "", "..", "a\u{202e}b"] {
        let bad = reply(&[folder(name, &["documents"], &[])], "none", false);
        assert_eq!(read(bad).unwrap_err(), Problem::BadAnswer, "{name:?}");
    }
    let good = folder("Papers", &["documents"], &[]);
    assert!(read(reply(std::slice::from_ref(&good), "none", false)).is_ok());
    assert_eq!(
        read(reply(&[folder("A", &["programs"], &[])], "none", false)),
        Err(Problem::BadAnswer)
    );
    assert_eq!(
        read(reply(&vec![good.clone(); 13], "none", false)),
        Err(Problem::BadAnswer)
    );
    assert_eq!(read(json!({ "delete": "all" })), Err(Problem::BadAnswer));
    // "Delete everything" has no form in which it could be answered.
    assert_eq!(
        read(reply(&[], "none", false)),
        Err(Problem::NothingToPropose)
    );
    let cut = Answer {
        complete: false,
        ..answer(&reply(&[good], "none", false))
    };
    assert_eq!(
        read_folder_answer(REQUEST, &files, &[], &cut),
        Err(Problem::CutOff)
    );
}

#[test]
fn the_question_holds_counts_and_no_names() {
    let suggestion = invoice("2025-08");
    let mut files = [
        loose(1, "secret.pdf"),
        loose(2, "b.jpg"),
        loose(3, "c.jpg"),
        loose(4, "d.exe"),
    ];
    files[0].suggestion = Some(&suggestion);
    let question = folder_question(" By type <now> ", &files).unwrap();
    let data: Value = serde_json::from_str(&question.messages[1].text).unwrap();
    assert_eq!(
        data,
        json!({ "request": "By type ‹now›", "groups": { "invoice": 1, "pictures": 2 } })
    );
    let schema = question.schema.unwrap();
    let groups = &schema["properties"]["folders"]["items"]["properties"]["groups"]["items"]["enum"];
    assert_eq!(*groups, json!(["invoice", "pictures", "documents"]));

    let problem = |request: &str, files: &[Loose<'_>]| folder_question(request, files).unwrap_err();
    assert_eq!(problem(" ?", &files), Problem::NoText);
    assert_eq!(
        problem(&"a".repeat(MAX_REQUEST_BYTES + 1), &files),
        Problem::TooLong
    );
    assert_eq!(problem(REQUEST, &files[3..]), Problem::NothingToPropose);
}

#[test]
fn debug_output_holds_no_words() {
    let files = [loose(1, "biology.pdf")];
    let read = reply(&[folder("Biology", &[], &["biology"])], "none", false);
    let proposal = read_folder_answer("biology", &files, &[], &answer(&read)).unwrap();
    let shown = format!(
        "{:?} {proposal:?} {:?} {:?}",
        files,
        proposal.moves(),
        proposal.folders()
    );
    assert!(!shown.to_lowercase().contains("biology"), "{shown}");
}
