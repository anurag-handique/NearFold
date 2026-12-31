//! Dates as they are written in India and in ISO 8601, in digits and with English or Hindi month names.

use crate::lexicon::Sense;
use crate::tokens::{Gap, Shape, Tokens};
use crate::{Date, Reason, Value, Watch, When};

/// Years outside of this are not taken for years.
const YEARS: std::ops::RangeInclusive<u16> = 1500..=2199;

/// Dates found together, up to but not with the token `end`.
struct Found {
    end: usize,
    dates: Vec<(usize, usize, Value<When>)>,
}

impl Found {
    fn one(from: usize, end: usize, readings: Vec<When>) -> Option<Self> {
        Some(Self {
            end,
            dates: vec![(from, end, Value::from_readings(readings)?)],
        })
    }
}

pub(crate) fn find(
    tokens: Tokens<'_>,
    dates: &mut Vec<Date>,
    watch: &mut Watch<'_>,
) -> Result<(), Reason> {
    let mut at = 0;
    while at < tokens.len() {
        watch.step()?;
        let found = match tokens.sense(at) {
            Sense::Month { .. } => month_first(tokens, at),
            _ if tokens.is_digits(at) => digits(tokens, at)
                .or_else(|| year_first(tokens, at))
                .or_else(|| day_range(tokens, at))
                .or_else(|| day_first(tokens, at)),
            _ => None,
        };
        let Some(found) = found else {
            at += 1;
            continue;
        };
        if !other_calendar(tokens, at, found.end) {
            dates.extend(found.dates.into_iter().map(|(from, to, value)| Date {
                span: tokens.span(from, to),
                value,
            }));
        }
        at = found.end;
    }
    Ok(())
}

/// A year of the Saka or Vikram calendar is not an ordinary year, and is not converted.
fn other_calendar(tokens: Tokens<'_>, from: usize, end: usize) -> bool {
    let after = end + usize::from(tokens.sign(end) == Some('('));
    // "वि.सं." is written before or after the date.
    let short = |at: usize| {
        tokens.word(at) == "वि"
            && tokens.sign(at + 1) == Some('.')
            && matches!(tokens.word(at + 2), "सं" | "स")
    };
    let before =
        |back: usize, found: &dyn Fn(usize) -> bool| from.checked_sub(back).is_some_and(found);
    let era = |at: usize| tokens.sense(at) == Sense::Era;
    era(after)
        || short(after)
        || before(1, &era)
        || before(4, &short)
        || (tokens
            .before(from)
            .is_some_and(|token| token.shape == Shape::Sign('.'))
            && before(2, &era))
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

fn day(year: u16, month: u16, day: u16) -> Option<When> {
    let (month, day) = (u8::try_from(month).ok()?, u8::try_from(day).ok()?);
    let exists = YEARS.contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in(year, month)).contains(&day);
    exists.then_some(When::Day { year, month, day })
}

fn day_of_year(month: u8, day: u16) -> Option<When> {
    let day = u8::try_from(day).ok()?;
    // 29 February exists in some years.
    (1..=days_in(2000, month))
        .contains(&day)
        .then_some(When::DayOfYear { month, day })
}

/// "26" can be 2026 or 1926.
fn centuries(short: u16) -> [u16; 2] {
    [2000 + short, 1900 + short]
}

/// The number is not the end of something longer, such as "1.15", "A15" or "₹15".
fn starts_clean(tokens: Tokens<'_>, at: usize) -> bool {
    let Some(before) = at.checked_sub(1) else {
        return true;
    };
    if matches!(tokens.sense(before), Sense::Mark(_)) {
        return false;
    }
    let dot_after_mark = tokens.sign(before) == Some('.')
        && before
            .checked_sub(1)
            .is_some_and(|mark| matches!(tokens.sense(mark), Sense::Mark(_)));
    if dot_after_mark {
        return false;
    }
    if tokens.gap(at) != Gap::None {
        return true;
    }
    match tokens.sign(before) {
        // Not a comma: the parts of a number after a comma have three digits, and a day has not.
        Some('.' | ':') => {
            tokens.gap(before) != Gap::None
                || !before
                    .checked_sub(1)
                    .is_some_and(|more| tokens.is_digits(more))
        }
        Some(_) => true,
        None => !tokens.is_latin(before),
    }
}

/// The number is not the start of something longer, such as "10:30", "20,000" or "5 lakh".
fn ends_clean(tokens: Tokens<'_>, end: usize) -> bool {
    if tokens.is_digits(end + 1) {
        // Only one to three digits can stand before the comma of a longer number.
        let year = tokens
            .number(end - 1)
            .is_some_and(|(_, length)| length == 4);
        match tokens.joined_sign(end) {
            Some('.' | ':') => return false,
            Some(',') if !year => return false,
            _ => {}
        }
    }
    if tokens.sign(end) == Some('%') || (tokens.gap(end) == Gap::None && tokens.is_latin(end)) {
        return false;
    }
    match tokens.sense(end) {
        Sense::Clock | Sense::Times(_) | Sense::Paise => false,
        // "15 Aug 2026 Rs 500": the sign belongs to the next number.
        Sense::Mark(_) | Sense::Money(_) => {
            tokens.is_digits(end + 1)
                || (tokens.sign(end + 1) == Some('.') && tokens.is_digits(end + 2))
        }
        _ => true,
    }
}

/// 15/08/2026, 15-08-26, 15.08.2026 and 2026-08-15.
fn digits(tokens: Tokens<'_>, at: usize) -> Option<Found> {
    let separator = tokens.sign(at + 1)?;
    let same_gaps = |allowed: Gap| (at + 1..at + 5).all(|part| tokens.gap(part) == allowed);
    let spaced = separator == '/' && same_gaps(Gap::Space);
    if !matches!(separator, '/' | '-' | '.')
        || tokens.sign(at + 3) != Some(separator)
        || !(same_gaps(Gap::None) || spaced)
    {
        return None;
    }
    let end = at + 5;
    let (first, first_length) = tokens.number(at)?;
    let (second, second_length) = tokens.number(at + 2)?;
    let (third, third_length) = tokens.number(at + 4)?;
    if second_length > 2 || !starts_clean(tokens, at) || !separate(tokens, at, end, separator) {
        return None;
    }
    match (first_length, third_length) {
        (4, 1 | 2) => Found::one(at, end, vec![day(first, second, third)?]),
        (1 | 2, 4) => Found::one(at, end, either_way(first, second, &[third])),
        (1 | 2, 2) => {
            // Section and version numbers and house numbers look like this too.
            let marked = |back: usize| {
                at.checked_sub(back)
                    .is_some_and(|before| tokens.sense(before) == Sense::NumberMark)
            };
            let after_dot = tokens
                .before(at)
                .is_some_and(|token| token.shape == Shape::Sign('.'));
            let full = first_length == 2 && second_length == 2;
            if marked(1) || (after_dot && marked(2)) || (separator != '/' && !full) {
                return None;
            }
            Found::one(at, end, either_way(first, second, &centuries(third)))
        }
        _ => None,
    }
}

/// Day first, as in India, and month first, as in the United States.
fn either_way(first: u16, second: u16, years: &[u16]) -> Vec<When> {
    let mut readings: Vec<When> = Vec::new();
    for &year in years {
        for reading in [day(year, second, first), day(year, first, second)] {
            readings.extend(reading.filter(|new| !readings.contains(new)));
        }
    }
    readings
}

/// Not a part of a longer number, such as a phone number, an address or "INV-12-10-2026".
fn separate(tokens: Tokens<'_>, at: usize, end: usize, separator: char) -> bool {
    let joined_before = at > 0 && tokens.joined_sign(at - 1) == Some(separator);
    if joined_before {
        let more = at.checked_sub(2);
        let word =
            more.is_some_and(|more| tokens.is_hindi(more) || tokens.sense(more) == Sense::DateWord);
        if !word {
            return false;
        }
    }
    let longer = tokens.joined_sign(end) == Some(separator)
        && (tokens.is_digits(end + 1) || tokens.is_latin(end + 1));
    // "2026-08-15T10:30"
    let time = tokens.gap(end) == Gap::None
        && tokens.word(end) == "T"
        && tokens.gap(end + 1) == Gap::None
        && tokens.is_digits(end + 1);
    let letters = tokens.gap(end) == Gap::None && tokens.is_latin(end) && !time;
    !longer && !letters
}

/// The month at a token, and the token after it. `named` is false for a short Hindi form without its
/// full stop, which can be another word: "जन" is also "people".
struct Month {
    month: u8,
    after: usize,
    /// Written with a capital, or in Hindi.
    capital: bool,
    named: bool,
}

fn month(tokens: Tokens<'_>, at: usize) -> Option<Month> {
    let Sense::Month { month, short } = tokens.sense(at) else {
        return None;
    };
    let dot = short && tokens.sign(at + 1) == Some('.') && tokens.gap(at + 1) == Gap::None;
    let hindi = tokens.is_hindi(at);
    Some(Month {
        month,
        after: at + 1 + usize::from(dot),
        capital: hindi || tokens.is_capital(at),
        named: !hindi || !short || dot,
    })
}

/// A full year at a token.
fn full_year(tokens: Tokens<'_>, at: usize) -> Option<u16> {
    let (year, length) = tokens.number(at)?;
    (length == 4 && YEARS.contains(&year) && ends_clean(tokens, at + 1)).then_some(year)
}

/// Skips a comma, "of" or "सन्" between month and year, or the sign that also stood before the month.
fn to_year(tokens: Tokens<'_>, at: usize, joint: Option<char>) -> usize {
    match tokens.sign(at) {
        Some(',') if tokens.gap(at) <= Gap::Space => {
            at + 1 + usize::from(tokens.sense(at + 1) == Sense::YearWord)
        }
        Some(sign) if Some(sign) == joint => at + 1,
        _ if matches!(tokens.sense(at), Sense::YearWord | Sense::Of) => at + 1,
        _ => at,
    }
}

/// 2026-Aug-15
fn year_first(tokens: Tokens<'_>, at: usize) -> Option<Found> {
    let (year, length) = tokens.number(at)?;
    let sign = tokens
        .joined_sign(at + 1)
        .filter(|sign| matches!(sign, '-' | '/'))?;
    let month = month(tokens, at + 2)?;
    if length != 4 || tokens.joined_sign(month.after) != Some(sign) {
        return None;
    }
    let (number, length) = tokens.number(month.after + 1)?;
    let end = month.after + 2;
    if length > 2 || !starts_clean(tokens, at) || !ends_clean(tokens, end) {
        return None;
    }
    Found::one(at, end, vec![day(year, month.month.into(), number)?])
}

/// The day of the month at a token, and the token after it: "15", "15th".
fn day_number(tokens: Tokens<'_>, at: usize) -> Option<(u16, usize, usize, bool)> {
    let (number, length) = tokens.number(at)?;
    let ordinal = tokens.sense(at + 1) == Sense::Ordinal && tokens.gap(at + 1) <= Gap::Space;
    let possible = length <= 2 && (1..=31).contains(&number);
    possible.then_some((number, length, at + 1 + usize::from(ordinal), ordinal))
}

/// 15 August 2026, 15th day of August, 2026, 15-Aug-26, 15 अगस्त
fn day_first(tokens: Tokens<'_>, at: usize) -> Option<Found> {
    let (number, _, mut next, _) = day_number(tokens, at)?;
    if !starts_clean(tokens, at) {
        return None;
    }
    if tokens.sense(next) == Sense::DayWord && tokens.sense(next + 1) == Sense::Of {
        next += 1;
    }
    let mut joint = None;
    if tokens.sense(next) == Sense::Of {
        next += 1;
    } else if let Some(sign @ ('-' | '/' | '.' | ',')) = tokens.sign(next) {
        // "500. May 2026" and "5, May 2026" are not "15.May.2026".
        tokens.joined_sign(next)?;
        joint = Some(sign);
        next += 1;
    }
    if tokens.gap(next) == Gap::Wide {
        return None;
    }
    let month = month(tokens, next)?;
    let year_at = to_year(tokens, month.after, joint);
    if let Some(year) = full_year(tokens, year_at) {
        // "30 February 2026" is no date, and "February 2026" is not what it says.
        let day = day(year, month.month.into(), number);
        return Some(Found {
            end: year_at + 1,
            dates: day
                .map(|day| (at, year_at + 1, Value::Clear(day)))
                .into_iter()
                .collect(),
        });
    }
    if !month.capital || !month.named {
        return None;
    }
    if let Some((years, end)) = short_year(tokens, year_at, month.after, joint) {
        let readings = years
            .into_iter()
            .filter_map(|year| day(year, month.month.into(), number))
            .collect();
        return Found::one(at, end, readings);
    }
    // "10 May be paid", "5 Dec-B"
    let next = tokens.word(month.after);
    let verb = month.month == 5 && matches!(next, "be" | "not" | "also" | "have");
    let longer = tokens.gap(month.after) == Gap::None && tokens.is_letters(month.after);
    if verb || longer {
        return None;
    }
    Found::one(at, month.after, vec![day_of_year(month.month, number)?])
}

/// "26", "'26" and "-26" after a day and a month.
fn short_year(
    tokens: Tokens<'_>,
    at: usize,
    after_month: usize,
    joint: Option<char>,
) -> Option<([u16; 2], usize)> {
    let quote = tokens.sign(at) == Some('\'') && tokens.gap(at + 1) == Gap::None;
    let at = at + usize::from(quote);
    let (short, length) = tokens.number(at)?;
    // After a comma or "of" two digits are more likely something else.
    let direct = quote || joint.is_some() || at == after_month;
    let near = (after_month..=at).all(|part| tokens.gap(part) <= Gap::Space);
    (length == 2 && direct && near && ends_clean(tokens, at + 1))
        .then_some((centuries(short), at + 1))
}

/// The sign or word between the two ends of a range. Gives the token after it.
pub(crate) fn range_joint(tokens: Tokens<'_>, at: usize) -> Option<usize> {
    let near = tokens.gap(at) <= Gap::Space && tokens.gap(at + 1) <= Gap::Space;
    let joint = tokens.sign(at) == Some('-') || tokens.sense(at) == Sense::To;
    (near && joint).then_some(at + 1)
}

/// 1-15 August 2026, 1 से 15 अगस्त: the first day has the month and year of the second.
fn day_range(tokens: Tokens<'_>, at: usize) -> Option<Found> {
    let (first, _, next, _) = day_number(tokens, at)?;
    let second_at = range_joint(tokens, next)?;
    let (second, _, _, _) = day_number(tokens, second_at)?;
    if first >= second || !starts_clean(tokens, at) {
        return None;
    }
    let mut found = day_first(tokens, second_at)?;
    let value = match found.dates.first()?.2.clear()? {
        When::Day { year, month, .. } => day(*year, (*month).into(), first)?,
        When::DayOfYear { month, .. } => day_of_year(*month, first)?,
        When::Month { .. } => return None,
    };
    found.dates.insert(0, (at, next, Value::Clear(value)));
    Some(found)
}

/// August 2026, August 15, 2026, Aug-26, अगस्त 2026
fn month_first(tokens: Tokens<'_>, at: usize) -> Option<Found> {
    let month = month(tokens, at)?;
    let number = u16::from(month.month);
    // "march 2026" and "may 2026" are rare enough to leave out, since both are ordinary words.
    if !month.capital && matches!(month.month, 3 | 5) {
        return None;
    }
    let joint = tokens
        .joined_sign(month.after)
        .filter(|sign| matches!(sign, '-' | '/'));
    let year_at = to_year(tokens, month.after, joint);
    if let Some(year) = full_year(tokens, year_at) {
        let month = month.month;
        return Found::one(at, year_at + 1, vec![When::Month { year, month }]);
    }

    let day_at = month.after + usize::from(joint.is_some());
    if tokens.gap(day_at) > Gap::Space && tokens.gap(day_at) != Gap::Line {
        return None;
    }
    if let Some((first, length, next, ordinal)) = day_number(tokens, day_at) {
        if let Some(found) = month_day_range(tokens, at, month.month, first, next) {
            return Some(found);
        }
        let year_at = to_year(tokens, next, joint);
        if let Some(year) = full_year(tokens, year_at) {
            return Found::one(at, year_at + 1, vec![day(year, number, first)?]);
        }
        let near = tokens.gap(day_at) <= Gap::Space;
        if !month.capital || !month.named || !near || !ends_clean(tokens, next) {
            return None;
        }
        let single = day_of_year(month.month, first);
        if ordinal || length == 1 {
            return Found::one(at, next, vec![single?]);
        }
        // "Aug 26" is a day or a year.
        let mut readings: Vec<When> = single.into_iter().collect();
        readings.extend(short_months(first, month.month));
        return Found::one(at, next, readings);
    }

    // "Aug-99" and "Aug '26" can only be a year.
    let quote = tokens.sign(day_at) == Some('\'') && tokens.gap(day_at + 1) == Gap::None;
    let year_at = day_at + usize::from(quote);
    let (short, length) = tokens.number(year_at)?;
    let marked = quote || joint.is_some();
    if length != 2 || !marked || !month.capital || !month.named || !ends_clean(tokens, year_at + 1)
    {
        return None;
    }
    Found::one(at, year_at + 1, short_months(short, month.month).into())
}

fn short_months(short: u16, month: u8) -> [When; 2] {
    centuries(short).map(|year| When::Month { year, month })
}

/// August 15-20, 2026
fn month_day_range(
    tokens: Tokens<'_>,
    at: usize,
    month: u8,
    first: u16,
    next: usize,
) -> Option<Found> {
    let second_at = range_joint(tokens, next)?;
    let (second, _, after, _) = day_number(tokens, second_at)?;
    let year_at = to_year(tokens, after, None);
    let year = full_year(tokens, year_at)?;
    if first >= second {
        return None;
    }
    let [start, end] = [first, second].map(|number| day(year, month.into(), number));
    Some(Found {
        end: year_at + 1,
        dates: vec![
            (at, next, Value::Clear(start?)),
            (second_at, year_at + 1, Value::Clear(end?)),
        ],
    })
}
