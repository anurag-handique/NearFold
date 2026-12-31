//! Deadlines and reminders. There is no reminder until the person makes one, and this crate shows none by
//! itself: the app asks [`due`] which ones to show.

use crate::timeline::{Fixes, Placed};
use crate::{DateCorrection, Day, Facts, FoundDate, Meaning, Source};
use std::collections::HashMap;

/// A date by which something is due, ends or renews.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadline<'a> {
    /// Show its line with it, because the meaning is a guess from the words there.
    pub found: &'a FoundDate,
    /// The first day of the month if no day is written. `None` if the date is unclear or has no year: the
    /// person has to correct it first.
    pub day: Option<Day>,
}

/// Made by the person for one deadline, and stored by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reminder {
    pub file: i64,
    /// [`FoundDate::key`]
    pub key: i64,
    /// The day of the deadline when the reminder was made.
    pub day: Day,
    /// How long before the deadline to show it.
    pub days_before: u16,
}

impl Deadline<'_> {
    /// `None` as long as the day is not known.
    pub fn remind(&self, days_before: u16) -> Option<Reminder> {
        Some(Reminder {
            file: self.found.source.file,
            key: self.found.key,
            day: self.day?,
            days_before,
        })
    }
}

/// Whether the document still says what the reminder was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceState {
    Same(Source),
    /// The date there was corrected later. `now` is `None` if it is no date any more.
    Corrected {
        source: Source,
        now: Option<Day>,
    },
    /// The line was changed, or the file is gone or was not given.
    NotFound,
}

/// A reminder to show now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    pub reminder: Reminder,
    /// Below zero if the day has passed.
    pub days_left: i32,
    pub source: SourceState,
}

/// Deadlines in the documents from `today` on, the next one first and those without a known day last.
pub fn deadlines<'a>(
    facts: impl IntoIterator<Item = &'a Facts>,
    corrections: &[DateCorrection],
    today: Day,
) -> Vec<Deadline<'a>> {
    let fixes = Fixes::new(corrections);
    let mut deadlines: Vec<Deadline<'a>> = facts
        .into_iter()
        .flat_map(|facts| &facts.dates)
        .filter(|found| found.meaning.is_some_and(Meaning::is_deadline))
        .filter_map(|found| {
            let day = match fixes.placed(found) {
                Placed::NotADate => return None,
                Placed::Open => None,
                Placed::At { first, when, .. } => {
                    let (_, last) = Day::range(when)?;
                    if last < today {
                        return None;
                    }
                    Some(first)
                }
            };
            Some(Deadline { found, day })
        })
        .collect();
    deadlines.sort_by_key(|deadline| (deadline.day.is_none(), deadline.day, deadline.found.source));
    deadlines
}

/// The reminders to show on `today`, the most urgent first. Give it the facts of the files that have
/// reminders. A reminder comes back every day until the app deletes it, also after its day has passed.
pub fn due<'a>(
    reminders: &[Reminder],
    facts: impl IntoIterator<Item = &'a Facts>,
    corrections: &[DateCorrection],
    today: Day,
) -> Vec<Notice> {
    let fixes = Fixes::new(corrections);
    let dates: HashMap<(i64, i64), &FoundDate> = facts
        .into_iter()
        .flat_map(|facts| &facts.dates)
        .map(|found| ((found.source.file, found.key), found))
        .collect();
    let mut notices: Vec<Notice> = reminders
        .iter()
        .filter_map(|reminder| {
            let source = match dates.get(&(reminder.file, reminder.key)) {
                None => SourceState::NotFound,
                Some(found) => {
                    let now = match fixes.placed(found) {
                        Placed::At { first, .. } => Some(first),
                        _ => None,
                    };
                    if now == Some(reminder.day) {
                        SourceState::Same(found.source)
                    } else {
                        SourceState::Corrected {
                            source: found.source,
                            now,
                        }
                    }
                }
            };
            // A correction to an earlier day must not come too late.
            let day = match source {
                SourceState::Corrected { now: Some(now), .. } => now.min(reminder.day),
                _ => reminder.day,
            };
            (today.days_until(day) <= i32::from(reminder.days_before)).then_some(Notice {
                reminder: *reminder,
                days_left: today.days_until(day),
                source,
            })
        })
        .collect();
    notices.sort_by_key(|notice| (notice.days_left, notice.reminder.file, notice.reminder.key));
    notices
}
