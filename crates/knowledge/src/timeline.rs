//! Dates of many documents in order, with the corrections of the person.

use crate::{Day, Facts, FoundDate, Meaning, Value, When};
use std::collections::HashMap;

/// What the person said about one date. It belongs to [`FoundDate::key`] in that file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateCorrection {
    pub file: i64,
    pub key: i64,
    pub fix: DateFix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFix {
    /// Check it with [`is_real`] before it is stored. A day that does not exist is ignored.
    Becomes(When),
    NotADate,
}

/// Whether the day or month exists.
pub fn is_real(when: When) -> bool {
    match when {
        // 29 February exists in some years.
        When::DayOfYear { month, day } => Day::new(2000, month, day).is_some(),
        _ => Day::range(when).is_some(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event<'a> {
    pub found: &'a FoundDate,
    /// The day, or a month without a day. Never without a year.
    pub when: When,
    /// The person corrected it or chose one reading.
    pub corrected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timeline<'a> {
    /// The earliest first. A month without a day stands at its start.
    pub events: Vec<Event<'a>>,
    /// Dates with more than one reading or without a year. Only the person can place them.
    pub open: Vec<&'a FoundDate>,
}

/// Puts the dates in order. Without `all`, only dates with a known meaning are given, and no dates of birth.
/// A date that the person corrected is always given.
pub fn timeline<'a>(
    facts: impl IntoIterator<Item = &'a Facts>,
    corrections: &[DateCorrection],
    all: bool,
) -> Timeline<'a> {
    let fixes = Fixes::new(corrections);
    let mut timeline = Timeline::default();
    let mut events: Vec<(Day, Event<'a>)> = Vec::new();
    for found in facts.into_iter().flat_map(|facts| &facts.dates) {
        let shown = all
            || found
                .meaning
                .is_some_and(|meaning| meaning != Meaning::Birth);
        match fixes.placed(found) {
            Placed::At {
                first,
                when,
                corrected,
            } if shown || corrected => events.push((
                first,
                Event {
                    found,
                    when,
                    corrected,
                },
            )),
            Placed::Open if shown => timeline.open.push(found),
            _ => {}
        }
    }
    events.sort_by_key(|(first, event)| (*first, event.found.source));
    timeline.events = events.into_iter().map(|(_, event)| event).collect();
    timeline
}

pub(crate) struct Fixes(HashMap<(i64, i64), DateFix>);

pub(crate) enum Placed {
    At {
        first: Day,
        when: When,
        corrected: bool,
    },
    Open,
    NotADate,
}

impl Fixes {
    /// The last correction of a date counts.
    pub fn new(corrections: &[DateCorrection]) -> Self {
        Self(
            corrections
                .iter()
                .filter(|correction| match correction.fix {
                    DateFix::Becomes(when) => is_real(when),
                    DateFix::NotADate => true,
                })
                .map(|correction| ((correction.file, correction.key), correction.fix))
                .collect(),
        )
    }

    pub fn placed(&self, found: &FoundDate) -> Placed {
        let (when, corrected) = match (self.0.get(&(found.source.file, found.key)), &found.value) {
            (Some(DateFix::NotADate), _) => return Placed::NotADate,
            (Some(DateFix::Becomes(when)), _) => (*when, true),
            (None, Value::Clear(when)) => (*when, false),
            (None, Value::Unclear(_)) => return Placed::Open,
        };
        Day::range(when).map_or(Placed::Open, |(first, _)| Placed::At {
            first,
            when,
            corrected,
        })
    }
}
