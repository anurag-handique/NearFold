//! Days of the calendar.

use nearfold_fields::When;
use std::fmt;

/// A day that exists. Earlier days are smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

/// `2026-04-03`
impl fmt::Display for Day {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

fn days_in(year: u16, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        _ => 31,
    }
}

impl Day {
    /// `None` if there is no such day.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        ((1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in(year, month)).contains(&day))
        .then_some(Self { year, month, day })
    }

    pub fn year(self) -> u16 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// Days from this day to another one, below zero if that is earlier.
    pub fn days_until(self, other: Self) -> i32 {
        other.number() - self.number()
    }

    /// Whole months from an earlier day to this one. Zero if that day is not earlier.
    pub fn months_since(self, earlier: Self) -> u32 {
        let months = |day: Self| u32::from(day.year) * 12 + u32::from(day.month);
        let last_not_full = u32::from(self.day < earlier.day);
        months(self).saturating_sub(months(earlier) + last_not_full)
    }

    /// Days since the start of the year 1.
    fn number(self) -> i32 {
        let before = i32::from(self.year) - 1;
        let months: i32 = (1..self.month)
            .map(|month| i32::from(days_in(self.year, month)))
            .sum();
        before * 365 + before / 4 - before / 100 + before / 400 + months + i32::from(self.day) - 1
    }

    /// The day, or the first and last day of a month. `None` without a year.
    pub(crate) fn range(when: When) -> Option<(Self, Self)> {
        match when {
            When::Day { year, month, day } => {
                let day = Self::new(year, month, day)?;
                Some((day, day))
            }
            When::Month { year, month } => {
                let first = Self::new(year, month, 1)?;
                let last = Self::new(year, month, days_in(year, month))?;
                Some((first, last))
            }
            When::DayOfYear { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: u16, month: u8, day: u8) -> Day {
        Day::new(year, month, day).unwrap()
    }

    #[test]
    fn days_and_months_are_counted() {
        assert_eq!(day(1970, 1, 1).days_until(day(2026, 12, 31)), 20_818);
        assert_eq!(day(2024, 2, 28).days_until(day(2024, 3, 1)), 2);
        assert_eq!(day(2025, 3, 1).days_until(day(2025, 2, 28)), -1);
        assert_eq!(day(2026, 12, 31).months_since(day(2026, 5, 31)), 7);
        assert_eq!(day(2026, 12, 30).months_since(day(2026, 5, 31)), 6);
        assert_eq!(day(2026, 1, 1).months_since(day(2026, 5, 31)), 0);
        for (year, month, day) in [
            (2025, 2, 29),
            (1900, 2, 29),
            (2025, 13, 1),
            (0, 1, 1),
            (2025, 4, 31),
        ] {
            assert_eq!(Day::new(year, month, day), None);
        }
    }
}
