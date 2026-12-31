//! Links, graph, timeline, reminders and checks over made-up documents.

mod common;

use common::{day, facts, with_passages};
use nearfold_knowledge::{
    Basis, Because, Correction, DateCorrection, DateFix, Document, Facts, Group, Item, Kind,
    Library, Meaning, Node, SourceState, State, When, check, deadlines, due, is_real, look,
    timeline,
};

fn office() -> Vec<Facts> {
    vec![
        facts(
            1,
            &[
                "Lease signed 12 November 2025 with Harbour Print Pvt. Ltd. and Mr. Ravi Kumar.",
                "The lease expires on 31 March 2027.",
            ],
        ),
        facts(
            2,
            &["Invoice date: 2 October 2025. From Harbour Print Private Limited"],
        ),
        facts(3, &["Dear Mr. Ravi Kumar, thank you. City Broadband Ltd."]),
        facts(4, &["Nothing here."]),
    ]
}

const PRINT: &str = "harbour print private limited";

#[test]
fn files_are_related_by_what_they_share_with_both_places() {
    let facts = office();
    let library = Library::new(&facts, &[], &[], &[]);
    let print = library.entity(Kind::Organisation, PRINT).unwrap();
    assert_eq!(
        print
            .files
            .iter()
            .map(|(file, _)| *file)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(library.entities(Kind::Organisation)[0].key, PRINT);
    let related = library.related(1, 10);
    assert_eq!(
        related.iter().map(|one| one.file).collect::<Vec<_>>(),
        [2, 3]
    );
    let shared = &related[0].because[0];
    assert_eq!((shared.here.file, shared.there.file), (1, 2));
    assert!(library.related(4, 10).is_empty() && library.related(99, 10).is_empty());
}

#[test]
fn the_person_can_correct_names() {
    let facts = office();
    let kind = Kind::Organisation;
    let key = PRINT.to_owned();
    let not_in = [Correction::NotInFile {
        file: 2,
        kind,
        key: key.clone(),
    }];
    let library = Library::new(&facts, &not_in, &[], &[]);
    assert_eq!(library.entity(kind, PRINT).unwrap().files.len(), 1);
    let never = [Correction::Never {
        kind,
        key: key.clone(),
    }];
    assert!(
        Library::new(&facts, &never, &[], &[])
            .entity(kind, PRINT)
            .is_none()
    );
    let other = "city broadband limited".to_owned();
    let same = [Correction::SameAs {
        kind,
        key: other.clone(),
        as_key: key.clone(),
    }];
    let library = Library::new(&facts, &same, &[], &[]);
    assert_eq!(library.entity(kind, PRINT).unwrap().files.len(), 3);
    // Round in a circle.
    let circle = [
        same[0].clone(),
        Correction::SameAs {
            kind,
            key,
            as_key: other,
        },
    ];
    Library::new(&facts, &circle, &[], &[]);
}

#[test]
fn topics_need_two_files_and_must_not_be_everywhere() {
    let mut all: Vec<Facts> = (0..8)
        .map(|file| facts(file, &["terms apply here terms apply"]))
        .collect();
    all[0] = facts(0, &["office lease, office lease. terms apply, terms apply"]);
    all[1] = facts(1, &["office lease, office lease. terms apply, terms apply"]);
    all[2] = facts(2, &["water bill, water bill"]);
    let library = Library::new(&all, &[], &[], &[]);
    let topics: Vec<&str> = library
        .entities(Kind::Topic)
        .iter()
        .map(|topic| topic.key.as_str())
        .collect();
    assert_eq!(topics, ["office lease"]);
}

#[test]
fn every_connection_in_the_graph_leads_to_a_source() {
    let facts = office();
    let groups = [Group {
        id: 7,
        files: vec![2, 4],
    }];
    let library = Library::new(&facts, &[], &[], &groups);
    let graph = library.graph(Node::File(1), 4, 100);
    assert_eq!(graph.nodes[0], Node::File(1));
    for node in [Node::File(4), Node::File(3), Node::Group(7)] {
        assert!(graph.nodes.contains(&node), "{node:?}");
    }
    assert!(!graph.cut);
    let mut seen = Vec::new();
    for edge in &graph.edges {
        let ends = [&graph.nodes[edge.one], &graph.nodes[edge.other]];
        match edge.because {
            Because::Text { source, .. } => assert!(ends.contains(&&Node::File(source.file))),
            Because::InGroup => assert!(ends.contains(&&Node::Group(7))),
        }
        let pair = (edge.one.min(edge.other), edge.one.max(edge.other));
        assert!(!seen.contains(&pair), "the same connection twice");
        seen.push(pair);
    }
    let small = library.graph(Node::File(1), 4, 3);
    assert!(small.cut && small.nodes.len() == 3);
    assert_eq!(library.graph(Node::File(1), 0, 10).nodes.len(), 1);
    assert!(library.graph(Node::File(99), 2, 10).nodes.is_empty());
    let date = facts[0].dates[0].key;
    let gone = [DateCorrection {
        file: 1,
        key: date,
        fix: DateFix::NotADate,
    }];
    let library = Library::new(&facts, &[], &gone, &groups);
    assert!(
        library
            .graph(Node::Date { file: 1, key: date }, 1, 10)
            .nodes
            .is_empty()
    );
}

#[test]
fn the_timeline_is_in_order_and_can_be_corrected() {
    let facts = [
        facts(
            1,
            &[
                "Due 5 March 2026. Paid February 2026. We met on 1 January 2026",
                "Born 5 May 1990",
            ],
        ),
        facts(2, &["Due 03/04/2026", "Due 7 March"]),
    ];
    let shown = |corrections: &[DateCorrection], all| -> Vec<String> {
        timeline(&facts, corrections, all)
            .events
            .iter()
            .map(|event| event.when.to_string())
            .collect()
    };
    assert_eq!(shown(&[], false), ["2026-02", "2026-03-05"]);
    assert_eq!(
        shown(&[], true),
        ["1990-05-05", "2026-01-01", "2026-02", "2026-03-05"]
    );
    let open = timeline(&facts, &[], false).open;
    assert_eq!(open.len(), 2);

    let fix = |found: &nearfold_knowledge::FoundDate, fix| DateCorrection {
        file: found.source.file,
        key: found.key,
        fix,
    };
    let real = When::Day {
        year: 2026,
        month: 4,
        day: 3,
    };
    let corrections = [
        fix(open[0], DateFix::Becomes(real)),
        fix(&facts[0].dates[0], DateFix::NotADate),
        // The meeting has no known meaning, but the person cared about it.
        fix(
            &facts[0].dates[2],
            DateFix::Becomes(When::Day {
                year: 2025,
                month: 12,
                day: 31,
            }),
        ),
        fix(
            &facts[0].dates[1],
            DateFix::Becomes(When::Day {
                year: 2025,
                month: 2,
                day: 30,
            }),
        ),
    ];
    assert!(
        is_real(real)
            && !is_real(When::Day {
                year: 2025,
                month: 2,
                day: 30
            })
    );
    assert_eq!(
        shown(&corrections, false),
        ["2025-12-31", "2026-02", "2026-04-03"]
    );
}

#[test]
fn reminders_exist_only_when_made_and_follow_their_source() {
    let one = facts(
        1,
        &[
            "Due 5 March 2026",
            "Expired 5 March 2020",
            "Due 03/04/2026",
            "Signed 6 March 2026",
        ],
    );
    let today = day(2026, 3, 1);
    let list = deadlines([&one], &[], today);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].day, Some(day(2026, 3, 5)));
    assert_eq!(list[0].found.meaning, Some(Meaning::Due));
    assert!(list[1].day.is_none() && list[1].remind(3).is_none());
    assert!(due(&[], [&one], &[], today).is_empty());

    let reminder = list[0].remind(3).unwrap();
    assert!(due(&[reminder], [&one], &[], today).is_empty());
    let notice = due(&[reminder], [&one], &[], day(2026, 3, 2))[0];
    assert_eq!(notice.days_left, 3);
    assert!(matches!(notice.source, SourceState::Same(_)));
    assert_eq!(
        due(&[reminder], [&one], &[], day(2026, 3, 7))[0].days_left,
        -2
    );

    let earlier = When::Day {
        year: 2026,
        month: 3,
        day: 3,
    };
    let fix = [DateCorrection {
        file: 1,
        key: reminder.key,
        fix: DateFix::Becomes(earlier),
    }];
    let notice = due(&[reminder], [&one], &fix, today)[0];
    assert_eq!(notice.days_left, 2);
    assert!(matches!(
        notice.source,
        SourceState::Corrected { now: Some(_), .. }
    ));
    let changed = facts(1, &["Due 9 March 2026"]);
    let notice = due(&[reminder], [&changed], &[], day(2026, 3, 4))[0];
    assert_eq!(notice.source, SourceState::NotFound);
}

fn item(words: &[&str], count: u16, most_months: Option<u32>, must_be_valid: bool) -> Item {
    Item {
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        count,
        most_months,
        must_be_valid,
    }
}

#[test]
fn a_set_of_documents_is_checked() {
    let today = day(2026, 12, 31);
    let items = [
        item(&["id card", "identity card"], 1, None, true),
        item(&["salary slip"], 3, None, false),
        item(&["bank statement"], 1, Some(3), false),
        item(&["reference letter"], 1, None, false),
        item(&["passport"], 1, None, true),
        item(&["", " - "], 1, None, false),
    ];
    let long = format!(
        "Application form\n{}\nPlease add a bank statement and a reference letter.",
        "text ".repeat(100)
    );
    let documents = [
        ("id-card.pdf", "Valid until 5 May 2030"),
        ("salary_slips_October.pdf", "October 2026"),
        ("scan1.pdf", "Salary slip for November 2026"),
        (
            "scan2.pdf",
            "City Bank\nBANK STATEMENT\n1 April 2026 to 15 May 2026",
        ),
        ("form.pdf", long.as_str()),
        ("passport.pdf", "Date of expiry 5 May 2020"),
    ];
    let mut hits = Vec::new();
    for ((name, text), file) in documents.into_iter().zip(1..) {
        let facts = facts(file, &[text]);
        hits.extend(with_passages(&[text], |passages| {
            look(
                &items,
                name,
                Some(today),
                &Document { file, passages },
                &facts,
                today,
            )
        }));
    }
    let results = check(&items, &hits, today);
    let states: Vec<State> = results.iter().map(|result| result.state).collect();
    assert_eq!(
        states,
        [
            State::Present,
            State::TooFew {
                found: 2,
                wanted: 3
            },
            State::Old { months: 7 },
            State::Missing,
            State::Ended {
                on: day(2020, 5, 5)
            },
            State::Missing,
        ]
    );
    // Only naming a document is not having it.
    assert_eq!(
        (results[3].mentioned.len(), results[2].mentioned.len()),
        (1, 1)
    );
    assert_eq!(results[0].found[0].basis, Basis::FileName);
    assert!(matches!(results[2].found[0].basis, Basis::Start(_)));
    // The latest slip first, with its place.
    assert_eq!(results[1].found[0].file, 3);
    assert!(results[1].found[0].date.unwrap().source.is_some());
}

#[test]
fn an_unknown_date_is_said_to_be_unknown() {
    let today = day(2026, 12, 31);
    let items = [
        item(&["lease"], 1, Some(2), false),
        item(&["lease"], 1, None, true),
    ];
    let facts = facts(1, &["no date"]);
    let hits = with_passages(&["no date"], |passages| {
        look(
            &items,
            "Lease.pdf",
            None,
            &Document { file: 1, passages },
            &facts,
            today,
        )
    });
    for result in check(&items, &hits, today) {
        assert_eq!(result.state, State::DateUnknown);
    }
}

/// Prints how long a large library takes: `cargo test --release -- --ignored large_library`.
#[test]
#[ignore = "a measurement"]
fn large_library() {
    let all: Vec<Facts> = (0..50_000)
        .map(|file| {
            let text = format!(
                "Mr. Ravi Kumar of Firm{0} Pvt. Ltd., due 5 March 2026. big plan{1}, big plan{1}",
                letters(file % 5000),
                letters(file % 300)
            );
            facts(file, &[&text])
        })
        .collect();
    let started = std::time::Instant::now();
    let library = Library::new(&all, &[], &[], &[]);
    println!("library {:?}", started.elapsed());
    let started = std::time::Instant::now();
    let related = library.related(1, 20).len();
    println!("{related} related {:?}", started.elapsed());
    let started = std::time::Instant::now();
    let nodes = library.graph(Node::File(1), 3, 200).nodes.len();
    println!("graph of {nodes} {:?}", started.elapsed());
    let started = std::time::Instant::now();
    println!(
        "{} events {:?}",
        timeline(&all, &[], false).events.len(),
        started.elapsed()
    );
}

fn letters(mut number: i64) -> String {
    let mut text = String::new();
    loop {
        text.push(char::from(b'a' + (number % 26) as u8));
        number /= 26;
        if number == 0 {
            return text;
        }
    }
}
