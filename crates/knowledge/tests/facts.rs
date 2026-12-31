//! People, organisations, topics and the meaning of dates in made-up texts.

mod common;

use common::{dates, facts, names, with_passages};
use nearfold_knowledge::{Document, Kind, Limits, Reason, read};
use std::time::{Duration, Instant};

#[test]
fn dates_get_their_meaning_from_the_words_beside_them() {
    let cases: &[(&str, &[&str])] = &[
        ("Payment is due on 5 March 2026.", &["2026-03-05 Due"]),
        ("Due date ........ 5 March 2026", &["2026-03-05 Due"]),
        (
            "Invoice date: 5 March 2026  Due date: 4 April 2026",
            &["2026-03-05 Issued", "2026-04-04 Due"],
        ),
        ("Reply by 5 March 2026", &["2026-03-05 Due"]),
        (
            "5 March 2026 is the last date for applications",
            &["2026-03-05 Due"],
        ),
        (
            "The lease, signed by both, expires at midnight on 31 March 2026.",
            &["2026-03-31 Ends"],
        ),
        (
            "Valid from 1 April 2025 to 31 March 2026",
            &["2025-04-01 Starts", "2026-03-31 Ends"],
        ),
        ("Renewal: March 2027", &["2027-03 Renews"]),
        ("Date: 5 March 2026", &["2026-03-05 Issued"]),
        ("Date of birth: 5 March 1990", &["1990-03-05 Birth"]),
        ("Due to rain on 5 March 2026 we stayed.", &["2026-03-05"]),
        ("We met on 5 March 2026", &["2026-03-05"]),
        (
            "The deadline moved. We met on 5 March 2026",
            &["2026-03-05"],
        ),
        ("The deadline\n5 March 2026", &["2026-03-05"]),
        ("Due 03/04/2026", &["? Due"]),
        ("अंतिम तिथि: 15 अगस्त 2026", &["2026-08-15 Due"]),
        ("15 अगस्त 2026 तक जमा करें", &["2026-08-15 Due"]),
        ("जन्म तिथि 15/08/1990", &["1990-08-15 Birth"]),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(text, expected)| dates(text) != *expected)
        .map(|(text, expected)| format!("{text:?}: {:?}, expected {expected:?}", dates(text)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_line_ends_with_its_sentence() {
    let text = "Rent is Rs. 500. It is due on 5 March 2026. Then we leave. Ok";
    let date = &facts(1, &[text]).dates[0];
    assert_eq!(&text[date.line.range()], "It is due on 5 March 2026.");
    let text = "It ended on 5 March 2026\nDeadline";
    let date = &facts(1, &[text]).dates[0];
    assert_eq!(&text[date.line.range()], "It ended on 5 March 2026");
    assert_eq!(date.meaning, None);
}

#[test]
fn people_are_found_by_a_title_or_a_label() {
    let cases: &[(&str, &[&str])] = &[
        (
            "We met Mr. Ravi Kumar and Dr Asha Rao yesterday.",
            &["Ravi Kumar", "Asha Rao"],
        ),
        ("Dear Mrs. Rao,", &["Rao?"]),
        ("Prof. A. P. Rao spoke.", &["A. P. Rao"]),
        ("Name: Asha Rao Father: Ravi Rao", &["Asha Rao?"]),
        (
            "Tenant: Asha Rao\nLandlord: Mr. Ravi Kumar",
            &["Asha Rao?", "Ravi Kumar"],
        ),
        ("12 Palm Dr New Delhi", &["New Delhi?"]),
        ("The company name: Asha", &[]),
        ("Name: Date: 5", &[]),
        ("MS Word and Mr. 5 and Mr", &[]),
        ("श्री रवि कुमार ने कहा", &["रवि कुमार"]),
        ("नाम: आशा राव", &["आशा राव?"]),
        ("Asha Rao wrote this.", &[]),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .map(|(text, expected)| (text, names(&facts(1, &[text]), Kind::Person), expected))
        .filter(|(_, found, expected)| found != *expected)
        .map(|(text, found, expected)| format!("{text:?}: {found:?}, expected {expected:?}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn one_organisation_is_not_a_person_too_and_spelling_is_evened_out() {
    let text = "From Harbour Print Pvt. Ltd. today.\n\nHarbour Print Private Limited was paid.";
    let facts = facts(1, &[text, "Name: Harbour Print Pvt Ltd"]);
    assert_eq!(
        names(&facts, Kind::Organisation),
        ["Harbour Print Pvt. Ltd"]
    );
    assert_eq!(names(&facts, Kind::Person), [""; 0]);
    let named = &facts.names[0];
    assert_eq!((named.count, named.sources.len()), (3, 3));
    assert_eq!(
        &text[named.sources[0].span.range()],
        "Harbour Print Pvt. Ltd"
    );
    assert_eq!(named.sources[2].passage, 2);
}

#[test]
fn topics_are_repeated_pairs_of_words() {
    let facts = facts(
        1,
        &[
            "The office lease is long. The office lease of the shop.",
            "Office lease and Mr. Ravi Kumar and Mr. Ravi Kumar",
        ],
    );
    assert_eq!(names(&facts, Kind::Topic), ["office lease?"]);
}

#[test]
fn the_key_of_a_date_stays_when_other_lines_change() {
    let one = facts(
        1,
        &["Due 5 March 2026\nDue 5 March 2026\nEnds 6 March 2026"],
    );
    let other = facts(
        1,
        &[
            "New line",
            "Due 5 March 2026",
            "Due 5 March 2026\nEnds  7 March 2026",
        ],
    );
    let keys: Vec<i64> = one.dates.iter().map(|date| date.key).collect();
    assert_ne!(keys[0], keys[1]);
    assert_eq!(other.dates[0].key, keys[0]);
    assert_eq!(other.dates[1].key, keys[1]);
    assert!(!keys.contains(&other.dates[2].key));
}

#[test]
fn limits_and_stopping_work() {
    with_passages(&["5 March 2026, 6 March 2026, 7 March 2026"], |passages| {
        let document = Document { file: 1, passages };
        let few = Limits {
            dates: 2,
            ..Limits::default()
        };
        let facts = read(&document, &few, &|| false).unwrap();
        assert_eq!((facts.dates.len(), facts.truncated), (2, true));
        assert_eq!(read(&document, &few, &|| true), Err(Reason::Cancelled));
        let none = Limits {
            time: Duration::ZERO,
            ..few
        };
        assert_eq!(read(&document, &none, &|| false), Err(Reason::TimedOut));
    });
}

#[test]
fn strange_texts_do_no_harm() {
    const PIECES: &[&str] = &[
        "Mr",
        ".",
        ":",
        " ",
        "  ",
        "\n",
        "\r\n",
        "Name",
        "Signed by",
        "A",
        "Rao",
        "रवि",
        "श्री",
        "्",
        "\u{200d}",
        "İ",
        "ß",
        "5 March 2026",
        "03/04/2026",
        "to",
        "due",
        "until",
        "तक",
        ";",
        "।",
        "Bank",
        "Pvt. Ltd.",
        "e\u{301}",
        "🙂",
        "\0",
        "-",
        "valid from",
    ];
    // A simple generator, so that a failure can be repeated.
    let mut state = 7_u64;
    for _ in 0..3_000 {
        let mut text = String::new();
        for _ in 0..30 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            text.push_str(PIECES[(state >> 33) as usize % PIECES.len()]);
        }
        let facts = facts(1, &[&text]);
        for named in &facts.names {
            assert!(
                named
                    .sources
                    .iter()
                    .all(|source| !text[source.span.range()].is_empty())
            );
        }
        for date in &facts.dates {
            assert!(
                date.line.start <= date.source.span.start && date.source.span.end <= date.line.end
            );
            assert!(text.get(date.line.range()).is_some());
        }
    }
}

#[test]
fn long_repeated_texts_take_linear_time() {
    for piece in [
        "Mr ",
        "Name: ",
        "5 March 2026 ",
        "Mr    ",
        "Name  :",
        "a",
        "due to ",
        ". ",
        "word other ",
    ] {
        let text = piece.repeat(1_000_000 / piece.len());
        let started = Instant::now();
        // Reaching the time limit is a fine end too. Hanging is not.
        let result = with_passages(&[&text], |passages| {
            read(&Document { file: 1, passages }, &Limits::default(), &|| {
                false
            })
        });
        assert!(result.is_ok(), "{piece:?}: {result:?}");
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "{piece:?}: {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn debug_output_has_no_document_text() {
    let facts = facts(
        1,
        &["Mr. Ravi Kumar of Harbour Print Pvt. Ltd., due 5 March 2026. secret plan secret plan"],
    );
    let shown = format!("{facts:?} {:?} {:?}", facts.names, facts.dates);
    for word in ["Ravi", "Harbour", "2026", "secret", "March"] {
        assert!(!shown.contains(word), "{shown}");
    }
}
