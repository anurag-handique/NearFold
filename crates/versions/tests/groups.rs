//! Made-up file names and estimates.

use nearfold_versions::{Cancelled, Decision, File, Group, Mark, Note, Pair, group};

fn files<'a>(names: &[&'a str]) -> Vec<File<'a>> {
    names
        .iter()
        .zip(1..)
        .map(|(name, id)| File {
            id,
            name,
            modified_ms: Some(id * 1000),
        })
        .collect()
}

fn pair(one: i64, other: i64, percent: u8) -> Pair {
    Pair {
        one,
        other,
        percent,
        same_text: false,
    }
}

fn run(files: &[File<'_>], pairs: &[Pair], decisions: &[Decision]) -> Vec<Group> {
    group(files, pairs, decisions, &|| false).unwrap()
}

fn ids(groups: &[Group]) -> Vec<Vec<i64>> {
    groups
        .iter()
        .map(|group| group.members.iter().map(|member| member.file).collect())
        .collect()
}

#[test]
fn versions_are_grouped_with_reasons_and_without_picking_one() {
    let mut files = files(&[
        "project-proposal-v1.docx",
        "proposal-final.docx",
        "project-proposal-v3.docx",
    ]);
    files[0].modified_ms = Some(9000);
    let groups = run(&files, &[pair(1, 3, 81), pair(3, 2, 93)], &[]);
    assert_eq!(ids(&groups), [[1, 3, 2]]);
    let first = &groups[0].members[0];
    assert_eq!(first.marks, [Mark::Number(vec![1])]);
    assert_eq!((first.reason.with, first.reason.percent), (3, Some(81)));
    assert!(first.reason.same_title);
    assert!(!groups[0].members[2].reason.same_title);
    assert_eq!(
        groups[0].notes,
        [
            Note::NumberAndDateDisagree {
                highest: 3,
                newest: 1
            },
            Note::ChangedAfterFinal { last: 2, newer: 1 },
        ]
    );
}

#[test]
fn documents_from_one_form_stay_apart() {
    for names in [
        ["invoice-0412.pdf", "invoice-0398.pdf"],
        ["statement-2025-10.pdf", "statement-2025-11.pdf"],
        ["contract Asha.docx", "contract Ravi.docx"],
        ["Lab report 1.docx", "Lab report 2.docx"],
        ["2024.pdf", "2025.pdf"],
    ] {
        assert!(
            run(&files(&names), &[pair(1, 2, 99)], &[]).is_empty(),
            "{names:?}"
        );
    }
    // The empty form does not join the filled ones to each other.
    let files = files(&["contract.docx", "contract Asha.docx", "contract Ravi.docx"]);
    let groups = run(
        &files,
        &[pair(1, 2, 95), pair(1, 3, 94), pair(2, 3, 99)],
        &[],
    );
    assert_eq!(ids(&groups), [[1, 2]]);
}

#[test]
fn a_number_at_the_end_is_a_version_only_next_to_the_plain_name() {
    let files = files(&["proposal.docx", "proposal 2.docx", "proposal10.docx"]);
    let pairs = [pair(1, 2, 80), pair(1, 3, 70)];
    assert_eq!(ids(&run(&files, &pairs, &[])), [[2, 3, 1]]);
    assert!(run(&files[1..], &[pair(2, 3, 90)], &[]).is_empty());
}

#[test]
fn little_in_common_is_not_enough() {
    let same = files(&["plan v1.docx", "plan v2.docx"]);
    assert!(run(&same, &[pair(1, 2, 59)], &[]).is_empty());
    assert!(run(&same, &[], &[]).is_empty());
    let spaces = files(&["projectplan v1.docx", "Project Plan.docx"]);
    assert_eq!(run(&spaces, &[pair(1, 2, 60)], &[]).len(), 1);
    let longer = files(&["plan.docx", "travel plan.docx"]);
    assert!(run(&longer, &[pair(1, 2, 89)], &[]).is_empty());
    assert_eq!(run(&longer, &[pair(1, 2, 90)], &[]).len(), 1);
}

#[test]
fn the_same_text_counts_under_any_name() {
    let files = files(&["scan-17.pdf", "lease 2025.pdf"]);
    let same = Pair {
        same_text: true,
        ..pair(1, 2, 100)
    };
    assert_eq!(run(&files, &[same], &[]).len(), 1);
}

#[test]
fn the_person_decides() {
    let files = files(&["plan v1.txt", "plan v2.txt", "plan v3.txt", "other.txt"]);
    let pairs = [pair(1, 2, 90), pair(2, 3, 80), pair(1, 3, 70)];
    assert_eq!(ids(&run(&files, &pairs, &[])), [[1, 2, 3]]);
    // Also not by way of a third file.
    let apart = Decision::Apart(3, 1);
    assert_eq!(ids(&run(&files, &pairs, &[apart])), [[1, 2]]);
    let groups = run(&files, &pairs, &[apart, Decision::Together(4, 3)]);
    assert_eq!(ids(&groups), [[1, 2], [3, 4]]);
    assert!(groups[1].members[0].reason.by_person);
    assert_eq!(groups[1].members[0].reason.percent, None);
}

#[test]
fn the_order_of_the_input_does_not_matter() {
    let mut files = files(&["a v1.txt", "a v2.txt", "a final.txt", "a b.txt", "a c.txt"]);
    let mut pairs = [
        pair(1, 2, 90),
        pair(4, 2, 95),
        pair(5, 1, 95),
        pair(3, 2, 70),
    ];
    let one = run(&files, &pairs, &[]);
    files.reverse();
    pairs.reverse();
    for pair in &mut pairs {
        std::mem::swap(&mut pair.one, &mut pair.other);
    }
    assert_eq!(run(&files, &pairs, &[]), one);
}

#[test]
fn strange_input_does_no_harm() {
    let mut files = files(&["", ".", "...", "()", "v", "(1)", "\u{202e}cod.exe", "०"]);
    for file in &mut files {
        file.modified_ms = None;
    }
    let mut pairs = vec![pair(1, 1, 100), pair(1, 99, 100)];
    for one in 1..=8 {
        for other in 1..=8 {
            pairs.push(pair(one, other, 255));
        }
    }
    let groups = run(
        &files,
        &pairs,
        &[Decision::Together(1, 1), Decision::Apart(2, 2)],
    );
    for group in &groups {
        assert!(group.members.len() > 1);
    }
    assert!(!format!("{files:?}").contains("cod"));
}

#[test]
fn it_can_be_cancelled_and_is_fast_enough() {
    let names: Vec<String> = (0..50_000)
        .map(|at| format!("doc{} v{}.txt", "x".repeat(at / 5 % 50), at % 5))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let files = files(&names);
    let pairs: Vec<Pair> = (1..50_000).map(|at| pair(at, at + 1, 90)).collect();
    assert_eq!(group(&files, &pairs, &[], &|| true), Err(Cancelled));
    let started = std::time::Instant::now();
    assert_eq!(run(&files, &pairs, &[]).len(), 10_000);
    assert!(started.elapsed().as_secs() < 20);
}
