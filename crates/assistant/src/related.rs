//! Which passages have to do with a question at all (AI-03). The search gives the best that there is, also when nothing
//! fits, so this decides what may be shown as related. Measured by `src-tauri/src/ai/quality.rs`.

use std::collections::{HashMap, HashSet};

use crate::pick::Weighed;
use crate::text::{alike, words};
use crate::{Near, Passage, Place, text};

/// How close a passage is in meaning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sense {
    /// The passage was not compared, so only its words can tell.
    Unknown,
    /// It was compared, and is too far away to count.
    Far,
    /// From 0 to 1.
    Near(f32),
}

/// What the person wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A question, with words that a document which answers it need not have.
    Question,
    /// Only what the documents should be about, so most of it must be there.
    Subject,
}

/// What the passage must share with the question when nothing is known about its meaning, as [`covered`] counts it.
const BY_WORDS: f32 = 0.4;
const OF_SUBJECT: f32 = 0.6;
/// The same when it is far away in meaning: then it mostly uses the same words for something else.
const THOUGH_FAR: f32 = 0.75;
/// With a known meaning, both count together. Similarities of the search model lie close to each other: below
/// `NOTHING` two texts have nothing to do with each other, and a step of 0.1 says as much as half of the words.
const TOGETHER: f32 = 0.6;
const NOTHING: f32 = 0.3;
const STEEP: f32 = 5.0;
/// Beside a passage that fits well, one that fits much less is only in the way.
const OF_BEST: f32 = 0.85;
/// Below this share of what is needed, words alone say that a passage cannot hold an answer either.
const HOPELESS: f32 = 0.5;

/// The share of what the question says that a passage and its title say too, from 0 to 1. Rare words count more.
fn covered(asked: &[Weighed], passage: &Passage) -> f32 {
    let own: HashSet<String> = words(&passage.title)
        .chain(words(&passage.text))
        .map(|(_, word)| word)
        .collect();
    let has = |word: &str| own.iter().any(|other| alike(word, other));
    let all: f32 = asked.iter().map(|one| one.weight).sum();
    let here: f32 = asked
        .iter()
        .filter(|one| has(&one.word) || one.meant.iter().any(|meant| has(meant)))
        .map(|one| one.weight)
        .sum();
    if all > 0.0 { here / all } else { 0.0 }
}

/// How well a passage fits. From 1 on it is related. It is no probability, so it is never shown.
fn fit(words: &[Weighed], passage: &Passage, sense: Sense, asked: Asked) -> f32 {
    let covered = covered(words, passage);
    match sense {
        Sense::Unknown if asked == Asked::Subject => covered / OF_SUBJECT,
        Sense::Unknown => covered / BY_WORDS,
        Sense::Far => covered / THOUGH_FAR,
        Sense::Near(similarity) => (covered + STEEP * (similarity - NOTHING)) / TOGETHER,
    }
}

/// What a question has to do with the passages that were found for it.
pub struct Related {
    /// The fit of each passage, in the order in which they were given.
    fits: Vec<f32>,
    /// At least one is near in meaning.
    near: bool,
}

impl Related {
    /// `senses` has one for each passage.
    #[must_use]
    pub fn new(words: &[Weighed], passages: &[Passage], senses: &[Sense], asked: Asked) -> Self {
        let fits = passages
            .iter()
            .zip(senses)
            .map(|(passage, sense)| fit(words, passage, *sense, asked))
            .collect();
        let near = senses.iter().any(|sense| matches!(sense, Sense::Near(_)));
        Self { fits, near }
    }

    fn best(&self) -> f32 {
        self.fits.iter().copied().fold(0.0, f32::max)
    }

    /// Nothing that was found can hold an answer, so no model has to read it. What is near in meaning is always read,
    /// even when it is too weak to be shown: an answer can be in other words than the question.
    #[must_use]
    pub fn is_hopeless(&self) -> bool {
        !self.near && self.best() < HOPELESS
    }

    /// The places of the related passages in the list that was given, the best first. Often there are none.
    #[must_use]
    pub fn order(&self) -> Vec<usize> {
        let least = (self.best() * OF_BEST).max(1.0);
        let mut order: Vec<usize> = (0..self.fits.len())
            .filter(|&at| self.fits[at] >= least)
            .collect();
        // Equal ones stay in the order of the search.
        order.sort_by(|&a, &b| self.fits[b].total_cmp(&self.fits[a]));
        order
    }

    /// One place for each related file, with its own words. The same text in another file is not named again.
    #[must_use]
    pub fn nearest(&self, question: &str, passages: &[Passage]) -> Vec<Near> {
        let (mut files, mut texts) = (HashSet::new(), HashMap::new());
        self.order()
            .into_iter()
            .filter_map(|at| passages.get(at))
            .filter(|passage| {
                files.insert(passage.file) && texts.insert(passage.text.as_str(), ()).is_none()
            })
            .map(|passage| Near {
                place: Place {
                    id: passage.id,
                    file: passage.file,
                },
                // Nothing in a document that speaks to an AI is repeated.
                quote: text::closest(&crate::pick::without_orders(&passage.text), question)
                    .unwrap_or_default(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn related(words: &[Weighed], passages: &[Passage], senses: &[Sense]) -> Related {
        Related::new(words, passages, senses, Asked::Question)
    }

    fn word(word: &str, weight: f32) -> Weighed {
        Weighed {
            word: word.into(),
            weight,
            meant: Vec::new(),
        }
    }

    fn passage(id: i64, text: &str) -> Passage {
        Passage {
            id,
            file: id,
            title: String::new(),
            text: text.into(),
        }
    }

    #[test]
    fn one_common_word_makes_nothing_related() {
        // "When does my passport expire?" and a note about a date.
        let asked = [
            word("passport", 7.0),
            word("expire", 6.0),
            word("date", 1.5),
        ];
        let found = [
            passage(1, "The date of the meeting."),
            passage(2, "Team and desk."),
        ];
        let found_for = related(&asked, &found, &[Sense::Unknown; 2]);
        assert!(found_for.order().is_empty() && found_for.is_hopeless());
        // The word that matters is enough.
        let found = [passage(3, "A passport lies in the drawer.")];
        let found_for = related(&asked, &found, &[Sense::Unknown]);
        assert_eq!(found_for.order(), [0]);
        // A weak match in meaning is not shown, but the model may still find the answer in it.
        let found = [passage(4, "Travel papers.")];
        let found_for = related(&asked, &found, &[Sense::Near(0.35)]);
        assert!(found_for.order().is_empty() && !found_for.is_hopeless());
    }

    #[test]
    fn meaning_finds_what_shares_no_word_and_holds_back_what_only_shares_words() {
        let asked = [word("elevator", 7.0), word("broken", 6.0)];
        let found = [
            passage(1, "The lift is out of order."),
            passage(2, "A broken cup."),
        ];
        let senses = [Sense::Near(0.5), Sense::Far];
        assert_eq!(related(&asked, &found, &senses).order(), [0]);
    }

    #[test]
    fn a_weak_match_is_not_named_beside_a_strong_one() {
        let asked = [word("club", 3.0), word("fee", 3.0), word("2025", 3.0)];
        let found = [
            passage(1, "The club has a fee."),
            passage(2, "The club fee of 2025."),
        ];
        let found_for = related(&asked, &found, &[Sense::Unknown; 2]);
        assert_eq!(found_for.order(), [1]);
        // Alone it would have been.
        assert_eq!(related(&asked, &found[..1], &[Sense::Unknown]).order(), [0]);
    }

    #[test]
    fn a_misspelt_word_counts_as_what_was_meant_and_copies_are_named_once() {
        let asked = [Weighed {
            meant: vec!["receipt".into()],
            ..word("recepit", 7.0)
        }];
        let found = [passage(1, "The receipt."), passage(2, "The receipt.")];
        let near = related(&asked, &found, &[Sense::Unknown; 2]).nearest("receipt", &found);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].quote, "The receipt.");
    }

    #[test]
    fn nothing_asked_or_found_is_nothing_related() {
        assert!(
            related(&[], &[passage(1, "x")], &[Sense::Unknown])
                .order()
                .is_empty()
        );
        assert!(related(&[word("x", 1.0)], &[], &[]).is_hopeless());
    }

    #[test]
    fn a_subject_needs_most_of_its_words() {
        let words = [word("horse", 6.0), word("racing", 6.0)];
        let found = [passage(1, "A horse in the garden.")];
        let order = |asked| Related::new(&words, &found, &[Sense::Unknown], asked).order();
        assert_eq!(order(Asked::Question), [0]);
        assert!(order(Asked::Subject).is_empty());
    }
}
