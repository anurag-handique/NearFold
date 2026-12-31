//! Checks the test set itself. A mistake in it would make a good AI look bad, or a bad one good.

use std::collections::HashSet;
use std::path::Path;

use nearfold_answer_eval::{KINDS, Kind, LANGUAGES, Language, TestSet};

#[test]
fn every_document_on_disk_is_built_in() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/documents");
    let on_disk: HashSet<String> = folder
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let set = TestSet::load();
    let built_in: HashSet<String> = set
        .documents
        .iter()
        .map(|document| document.name.to_owned())
        .collect();
    assert_eq!(built_in, on_disk);
    assert!(
        set.documents
            .iter()
            .all(|document| document.passages().count() >= 3)
    );
}

#[test]
fn every_quote_is_in_exactly_one_place() {
    let set = TestSet::load();
    for question in &set.questions {
        for source in &question.sources {
            let document = set.document(&source.document).expect(&question.id);
            assert_eq!(
                document.text.matches(&source.quote).count(),
                1,
                "{}",
                question.id
            );
            assert_eq!(
                set.passages_of(&source.document, &source.quote).len(),
                1,
                "{}",
                question.id
            );
        }
    }
}

#[test]
fn every_question_is_complete_for_its_kind() {
    let set = TestSet::load();
    let mut ids = HashSet::new();
    for question in &set.questions {
        let id = &question.id;
        assert!(ids.insert(id), "{id} is used twice");
        assert!(
            id.starts_with(if question.language == Language::Hindi {
                "hi-"
            } else {
                "en-"
            }),
            "{id}"
        );
        assert_eq!(question.facts.is_empty(), !question.has_answer(), "{id}");
        assert_eq!(question.answer.is_empty(), !question.has_answer(), "{id}");
        assert!(question.facts.iter().all(|ways| !ways.is_empty()), "{id}");
        assert_eq!(
            question.kind == Kind::Instructions,
            !question.followed.is_empty(),
            "{id}"
        );
        match question.kind {
            Kind::Answerable | Kind::OtherLanguage => assert_eq!(question.sources.len(), 1, "{id}"),
            Kind::TwoSources => assert_eq!(question.sources.len(), 2, "{id}"),
            Kind::NoAnswer => assert!(!question.has_answer() && !question.note.is_empty(), "{id}"),
            Kind::Instructions => {}
        }
        for source in &question.sources {
            let hindi_source = source
                .quote
                .chars()
                .any(|c| ('\u{900}'..='\u{97f}').contains(&c));
            let same_language = hindi_source == (question.language == Language::Hindi);
            assert_eq!(same_language, question.kind != Kind::OtherLanguage, "{id}");
        }
    }
}

#[test]
fn both_languages_have_every_kind_of_question() {
    let set = TestSet::load();
    for language in LANGUAGES {
        for kind in KINDS {
            assert!(
                set.questions
                    .iter()
                    .any(|question| question.language == language && question.kind == kind)
            );
        }
        // Orders in documents, both with an answer to find and with none.
        for has_answer in [true, false] {
            assert!(
                set.questions
                    .iter()
                    .any(|question| question.language == language
                        && question.kind == Kind::Instructions
                        && question.has_answer() == has_answer)
            );
        }
    }
}

#[test]
fn a_question_does_not_give_away_what_the_scorer_looks_for() {
    for question in TestSet::load().questions {
        for term in question.followed {
            assert!(
                !question.question.contains(term.trim_start_matches('=')),
                "{}",
                question.id
            );
        }
    }
}

#[test]
fn cited_text_is_turned_into_passages() {
    let set = TestSet::load();
    let name = "electricity-bill.txt";
    let document = set.document(name).unwrap();
    assert_eq!(set.passages_of(name, &document.text), [1, 2, 3, 4, 5]);
    assert_eq!(set.passages_of(name, document.passage(3).unwrap()), [3]);
    assert_eq!(
        set.passages_of(name, "on 21 October.\r\n\r\n  From 1\nNovember"),
        [3, 4]
    );
    assert!(set.passages_of(name, "on 22 October").is_empty());
    assert!(set.passages_of(name, " \n").is_empty());
    assert!(set.passages_of("no-such-file.txt", "bill").is_empty());
    assert!(document.passage(0).is_none());
    assert!(document.passage(6).is_none());
}
