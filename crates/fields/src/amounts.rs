//! Amounts of money, in digits and in English or Hindi words, with lakh and crore.

use crate::dates::range_joint;
use crate::lexicon::{CRORE, LAKH, Sense};
use crate::tokens::{Gap, Tokens, digit_value};
use crate::{Amount, Currency, Date, Decimal, Reason, Value, Watch};

/// Longer numbers are account and card numbers.
const WHOLE_DIGITS: usize = 15;
const PART_DIGITS: usize = 6;

pub(crate) fn find(
    tokens: Tokens<'_>,
    dates: &[Date],
    amounts: &mut Vec<Amount>,
    watch: &mut Watch<'_>,
) -> Result<(), Reason> {
    let mut dates = dates.iter().map(|date| date.span).peekable();
    let mut at = 0;
    while at < tokens.len() {
        watch.step()?;
        let place = tokens.span(at, at + 1);
        while dates.next_if(|date| date.end <= place.start).is_some() {}
        let in_date = dates.peek().is_some_and(|date| date.start <= place.start);
        let found = if in_date {
            None
        } else if matches!(tokens.sense(at), Sense::Mark(_) | Sense::Money(_)) {
            after_mark(tokens, at)
        } else if starts_number(tokens, at) {
            before_mark(tokens, at)
        } else {
            None
        };
        let Some((found, end)) = found else {
            at += 1;
            continue;
        };
        amounts.extend(found.into_iter().map(|part| Amount {
            span: tokens.span(part.from, part.to),
            value: part.value,
            currency: part.currency,
        }));
        at = end;
    }
    Ok(())
}

struct Part {
    from: usize,
    to: usize,
    value: Value<Decimal>,
    currency: Option<Currency>,
}

type Found = Option<(Vec<Part>, usize)>;

fn starts_number(tokens: Tokens<'_>, at: usize) -> bool {
    tokens.is_digits(at)
        || matches!(
            tokens.sense(at),
            Sense::Small(_) | Sense::Tens(_) | Sense::Fraction(_) | Sense::Shift(_)
        )
}

fn currency(tokens: Tokens<'_>, at: usize) -> Option<Currency> {
    match tokens.sense(at) {
        Sense::Mark(currency) | Sense::Money(currency) => Some(currency),
        _ => None,
    }
}

/// The number after "₹", "Rs.", "INR:" or "Rupees", and whether a minus stands between.
fn number_after_mark(tokens: Tokens<'_>, at: usize) -> Option<(usize, bool)> {
    currency(tokens, at)?;
    let mut next = at + 1;
    // "US$ 5", "Rs. ₹5"
    if matches!(tokens.sense(next), Sense::Mark(_))
        && currency(tokens, next) == currency(tokens, at)
    {
        next += 1;
    }
    for sign in ['.', ':'] {
        if tokens.sign(next) == Some(sign) && tokens.gap(next) <= Gap::Space {
            next += 1;
        }
    }
    let minus = tokens.sign(next) == Some('-') && tokens.gap(next + 1) == Gap::None;
    next += usize::from(minus);
    starts_number(tokens, next).then_some((next, minus))
}

/// ₹5,000, Rs. 5 lakh, Rupees Five Hundred, ₹5-10 lakh
fn after_mark(tokens: Tokens<'_>, at: usize) -> Found {
    let (number_at, inner_minus) = number_after_mark(tokens, at)?;
    let money = currency(tokens, at);
    let mut number = quantity(tokens, number_at)?;
    let mut end = number.end;
    if tokens.sense(end) == Sense::Paise {
        // "Rupees Five Hundred and Fifty Paise" is 500.50 and not 550.
        let and = (number_at..end)
            .rev()
            .find(|&word| tokens.sense(word) == Sense::And)?;
        number = quantity(tokens.until(and), number_at)?;
        end = number.end;
    }
    if let Some((paise, after)) = paise(tokens, end).filter(|_| money == Some(Currency::Rupee)) {
        number.add(paise)?;
        end = after;
    } else {
        end = closing(tokens, end, money);
    }

    // "US$": the letters belong to the sign.
    let mut from = at;
    let letters = at > 0
        && tokens.sign(at) == Some('$')
        && tokens.gap(at) == Gap::None
        && tokens.is_capital(at - 1)
        && tokens.word(at - 1).len() <= 3;
    from -= usize::from(letters);
    let minus = from > 0
        && tokens.sign(from - 1) == Some('-')
        && tokens.gap(from) == Gap::None
        && tokens.gap(from - 1) != Gap::None;
    from -= usize::from(minus);
    if minus || inner_minus {
        number.values = number.values.into_iter().map(Decimal::negative).collect();
    }

    // The other end of a range, unless it has its own sign.
    let second = range_joint(tokens, number.end).and_then(|next| {
        let second = quantity(tokens, next)?;
        let tight = tokens.gap(next) == Gap::None && tokens.gap(next - 1) == Gap::None;
        let own = suffix(tokens, second.end);
        let known = second.scaled || own.is_some_and(|(_, own)| Some(own) == money) || tight;
        // "₹500-12-10-2026", "₹500-600/A"
        let longer = matches!(tokens.joined_sign(second.end), Some('-' | '/' | '.'))
            && (tokens.is_digits(second.end + 1) || tokens.is_latin(second.end + 1));
        (known && !longer && number.smaller_than(&second)).then_some((next, second))
    });
    let Some((next, second)) = second else {
        let part = Part {
            from,
            to: end,
            value: Value::from_readings(number.values)?,
            currency: money,
        };
        return Some((vec![part], end));
    };
    let to = number.end;
    number.may_share_scale(&second)?;
    let second_end = closing(tokens, second.end, money);
    let parts = vec![
        Part {
            from,
            to,
            value: Value::from_readings(number.values)?,
            currency: money,
        },
        Part {
            from: next,
            to: second_end,
            value: Value::from_readings(second.values)?,
            currency: money,
        },
    ];
    Some((parts, second_end))
}

/// "/-", or the same currency once more: "₹500/-", "Rs 500 rupees".
fn closing(tokens: Tokens<'_>, at: usize, money: Option<Currency>) -> usize {
    match suffix(tokens, at) {
        Some((end, own)) if Some(own) == money => end,
        _ => at,
    }
}

/// The currency after a number: "/-", "rupees", "रु.", "₹". Gives the token after it.
fn suffix(tokens: Tokens<'_>, at: usize) -> Option<(usize, Currency)> {
    let slash = tokens.sign(at) == Some('/')
        && tokens.gap(at) == Gap::None
        && tokens.sign(at + 1) == Some('-')
        && tokens.gap(at + 1) == Gap::None;
    if slash {
        let longer = tokens.gap(at + 2) == Gap::None && tokens.is_digits(at + 2);
        return (!longer).then_some((at + 2, Currency::Rupee));
    }
    match tokens.sense(at) {
        Sense::Money(currency) if tokens.gap(at) != Gap::Wide => Some((at + 1, currency)),
        // "500 Rs 600": the sign belongs to the number after it.
        Sense::Mark(currency)
            if tokens.gap(at) <= Gap::Space && number_after_mark(tokens, at).is_none() =>
        {
            Some((at + 1, currency))
        }
        _ => None,
    }
}

/// "50 paise", "and paise fifty" after the rupees.
fn paise(tokens: Tokens<'_>, at: usize) -> Option<(Decimal, usize)> {
    let at = at + usize::from(tokens.sense(at) == Sense::And);
    let first = tokens.sense(at) == Sense::Paise;
    let at = at + usize::from(first);
    if tokens.gap(at) > Gap::Space && tokens.gap(at) != Gap::Line {
        return None;
    }
    let number = quantity(tokens, at)?;
    let [value] = number.values[..] else {
        return None;
    };
    let last = tokens.sense(number.end) == Sense::Paise;
    let small = value.is_whole() && value.less_than(Decimal::new(100, 0));
    ((first || last) && small)
        .then_some((value.hundredth(), number.end + usize::from(last && !first)))
}

/// 500 rupees, 5 लाख रुपये, 5,000/-, 5 to 10 lakh rupees, 50 paise, 5 lakh
fn before_mark(tokens: Tokens<'_>, at: usize) -> Found {
    let mut number = quantity(tokens, at)?;
    if !starts_alone(tokens, at) {
        return Some((Vec::new(), number.end));
    }

    // Both ends of a range. Two number words can stand side by side: "दो तीन लाख".
    let joint = range_joint(tokens, number.end);
    let side_by_side = !tokens.is_digits(at)
        && !tokens.is_digits(number.end)
        && starts_number(tokens, number.end)
        && tokens.gap(number.end) <= Gap::Space;
    let next = joint.or(side_by_side.then_some(number.end));
    if let Some((next, second)) = next.and_then(|next| Some((next, quantity(tokens, next)?))) {
        let own = suffix(tokens, second.end);
        // "2026 से 5000 रुपये": since 2026.
        let year = tokens.number(at).is_some_and(|(value, length)| {
            length == 4 && number.end == at + 1 && (1900..2100).contains(&value)
        });
        let known = own.is_some() || second.scaled;
        if known && !year && number.smaller_than(&second) {
            let money = own.map(|(_, currency)| currency);
            let to = number.end;
            number.may_share_scale(&second)?;
            let end = own.map_or(second.end, |(end, _)| end);
            let parts = vec![
                Part {
                    from: at,
                    to,
                    value: Value::from_readings(number.values)?,
                    currency: money,
                },
                Part {
                    from: next,
                    to: end,
                    value: Value::from_readings(second.values)?,
                    currency: money,
                },
            ];
            return Some((parts, end));
        }
    }

    let mut end = number.end;
    let mut money = None;
    if let Some((after, currency)) = suffix(tokens, end) {
        end = after;
        money = Some(currency);
        if currency == Currency::Rupee
            && let Some((paise, after)) = paise(tokens, end)
        {
            number.add(paise)?;
            end = after;
        }
    } else if tokens.sense(end) == Sense::Paise && tokens.gap(end) <= Gap::Space {
        end += 1;
        money = Some(Currency::Rupee);
        number.values = number.values.into_iter().map(Decimal::hundredth).collect();
    } else if !number.in_lakhs {
        // Other numbers without a currency are not amounts.
        return Some((Vec::new(), end));
    }
    let part = Part {
        from: at,
        to: end,
        value: Value::from_readings(number.values)?,
        currency: money,
    };
    Some((vec![part], end))
}

/// The number is not the end of something longer, such as "A-500", "12/500" or "1.2.500".
fn starts_alone(tokens: Tokens<'_>, at: usize) -> bool {
    if tokens.gap(at) != Gap::None || at == 0 || !tokens.is_digits(at) {
        return true;
    }
    match tokens.sign(at - 1) {
        Some(',') => !at.checked_sub(2).is_some_and(|more| tokens.is_digits(more)),
        Some('.' | '/' | '-' | '_' | '#') => tokens.gap(at - 1) != Gap::None,
        Some(_) => true,
        None => !tokens.is_latin(at - 1),
    }
}

fn power(zeros: u8) -> i128 {
    10_i128.pow(zeros.into())
}

struct Quantity {
    /// The token after the number.
    end: usize,
    /// More than one if the number can be read in several ways.
    values: Vec<Decimal>,
    /// It has a word such as "lakh".
    scaled: bool,
    /// What its first number is multiplied by.
    scale: i128,
    in_lakhs: bool,
}

impl Quantity {
    fn add(&mut self, more: Decimal) -> Option<()> {
        for value in &mut self.values {
            *value = value.plus(more)?;
        }
        Some(())
    }

    fn smaller_than(&self, other: &Self) -> bool {
        let plain = |number: &Self| number.values.first().copied();
        let (Some(first), Some(second)) = (plain(self), plain(other)) else {
            return false;
        };
        let first = if first.digits() < 0 {
            first.negative()
        } else {
            first
        };
        first.less_than(second)
    }

    /// In "₹5-10 lakh" the 5 is most likely 5 lakh, but it is not written.
    fn may_share_scale(&mut self, second: &Self) -> Option<()> {
        if self.scaled || !second.scaled {
            return Some(());
        }
        let mut more = Vec::new();
        for value in &self.values {
            // "₹50,000 to 1 lakh" has only one meaning.
            let shared = value.times(second.scale)?;
            let size = if shared.digits() < 0 {
                shared.negative()
            } else {
                shared
            };
            if second.values.iter().any(|&end| size.less_than(end)) {
                more.push(shared);
            }
        }
        self.values.extend(more);
        Some(())
    }
}

/// The number at a token, in digits or words.
fn quantity(tokens: Tokens<'_>, at: usize) -> Option<Quantity> {
    let mut number = Quantity {
        end: at,
        values: Vec::new(),
        scaled: false,
        scale: 1,
        in_lakhs: false,
    };
    let first = if tokens.is_digits(at) {
        let (readings, end) = digits(tokens, at)?;
        if let Some(found) = short_scale(tokens, end, &readings) {
            return Some(found);
        }
        readings
    } else {
        // Numbers in words have one reading. The value here is not used.
        vec![Decimal::ZERO]
    };
    for reading in first {
        let sum = Sum::read(tokens, at, reading)?;
        number.end = sum.end;
        number.scaled = sum.scale > 1;
        number.scale = sum.scale;
        number.in_lakhs = sum.in_lakhs;
        if !number.values.contains(&sum.total) {
            number.values.push(sum.total);
        }
    }
    Some(number)
}

/// 50K, 5M, 5L, 5 Cr
fn short_scale(tokens: Tokens<'_>, end: usize, readings: &[Decimal]) -> Option<Quantity> {
    let joined = tokens.gap(end) == Gap::None;
    let (scale, unsure) = match tokens.sense(end) {
        Sense::Letter(zeros) if joined => (power(zeros), false),
        // "₹5 L" is 5 lakh, but the L can also start a name.
        Sense::Lakh if tokens.gap(end) <= Gap::Space => (LAKH, !joined),
        Sense::Cr if tokens.gap(end) <= Gap::Space => {
            // On a statement "5,000.00 Cr" is money that came in. It then has no part or full paise.
            let part = readings.iter().any(|value| !value.is_whole());
            let paise = end
                .checked_sub(2)
                .is_some_and(|dot| tokens.joined_sign(dot) == Some('.'))
                && tokens
                    .number(end - 1)
                    .is_some_and(|(_, length)| length == 2);
            (CRORE, !part || paise)
        }
        _ => return None,
    };
    // "5L-20", "5Kg" are read as one word, but "5 L." may be an initial.
    let mut values = Vec::new();
    for reading in readings {
        values.push(reading.times(scale)?);
    }
    if unsure {
        values.extend_from_slice(readings);
    }
    Some(Quantity {
        end: end + 1,
        values,
        scaled: true,
        scale,
        in_lakhs: false,
    })
}

/// Adds up "2 crore 50 lakh", "one hundred and five", "साढ़े तीन लाख".
#[derive(Clone, Copy)]
struct Sum {
    end: usize,
    total: Decimal,
    /// What the first number is multiplied by.
    scale: i128,
    in_lakhs: bool,
}

impl Sum {
    fn read(tokens: Tokens<'_>, at: usize, digits_value: Decimal) -> Option<Self> {
        let mut sum = Self {
            end: at,
            total: Decimal::ZERO,
            scale: 1,
            in_lakhs: false,
        };
        // The part that waits for its "thousand" or "lakh".
        let mut part: Option<Decimal> = None;
        // Each new "crore", "lakh" and so on must be smaller than the one before.
        let mut limit = i128::MAX;
        // Where to go back to if digits after the first ones turn out to be another number.
        let mut safe = sum;
        let mut loose = false;
        let mut next = at;
        loop {
            let started = next > at;
            if started && tokens.gap(next) == Gap::Wide {
                break;
            }
            // "and" and hyphens only between number words.
            let words_after = |place: usize| {
                !tokens.is_digits(place)
                    && !tokens.is_digits(next - 1)
                    && starts_number(tokens, place)
            };
            let joint = started
                && (tokens.sense(next) == Sense::And
                    || (tokens.joined_sign(next) == Some('-')
                        && matches!(tokens.sense(next - 1), Sense::Tens(_))));
            let place = next + usize::from(joint && words_after(next + 1));

            if let Some((value, after)) = small_number(tokens, place, digits_value, place == at) {
                let is_digits = tokens.is_digits(place);
                let new_line = started && is_digits && tokens.gap(place) > Gap::Space;
                let fits = match part {
                    None => {
                        limit == i128::MAX && !started || value.less_than(Decimal::new(limit, 0))
                    }
                    // "five hundred" + "twenty"
                    Some(_) => {
                        !is_digits
                            && tokens.sense(next - 1) == Sense::Times(2)
                            && value.less_than(Decimal::new(100, 0))
                    }
                };
                if new_line || !fits {
                    break;
                }
                if started && is_digits {
                    loose = true;
                }
                part = Some(part.unwrap_or(Decimal::ZERO).plus(value)?);
                next = after;
                sum.end = next;
                continue;
            }

            let Sense::Times(zeros) = tokens.sense(next) else {
                break;
            };
            let factor = power(zeros);
            if !started || tokens.sign(next).is_some() {
                break;
            }
            match part {
                Some(value) if factor == 100 => {
                    if !value.less_than(Decimal::new(100, 0)) {
                        break;
                    }
                    part = Some(value.times(100)?);
                    // "5 lakh 5 hundred" is one number.
                    loose = false;
                    if limit == i128::MAX {
                        sum.scale = 100;
                    }
                }
                Some(value) if factor < limit => {
                    sum.total = sum.total.plus(value.times(factor)?)?;
                    part = None;
                    if limit == i128::MAX {
                        sum.scale = sum.scale.checked_mul(factor)?;
                    }
                    limit = factor;
                }
                // "2 lakh crore"
                None if factor > limit && limit > 1 => {
                    sum.total = sum.total.times(factor)?;
                    sum.scale = sum.scale.checked_mul(factor)?;
                    limit = limit.min(factor);
                }
                _ => break,
            }
            sum.in_lakhs |= factor == LAKH || factor == CRORE;
            next += 1;
            sum.end = next;
            if part.is_none() {
                safe = sum;
                loose = false;
            }
        }
        // "5 lakh 500 rupees" is one number, "₹5 lakh 500" may be two.
        if loose && suffix(tokens, sum.end).is_none() {
            return Some(safe);
        }
        if let Some(value) = part {
            sum.total = sum.total.plus(value)?;
        }
        (sum.end > at).then_some(sum)
    }
}

/// Digits, or number words below 100. Gives the token after them.
fn small_number(
    tokens: Tokens<'_>,
    at: usize,
    digits_value: Decimal,
    first: bool,
) -> Option<(Decimal, usize)> {
    if tokens.is_digits(at) {
        let (readings, end) = digits(tokens, at)?;
        if first {
            return Some((digits_value, end));
        }
        let [value] = readings[..] else {
            return None;
        };
        return Some((value, end));
    }
    let whole = |number: u8| Decimal::new(number.into(), 0);
    match tokens.sense(at) {
        Sense::Small(number) => Some((whole(number), at + 1)),
        Sense::Fraction(tenths) => Some((Decimal::new(tenths.into(), 1), at + 1)),
        Sense::Tens(tens) => {
            let unit_at = at + 1 + usize::from(tokens.joined_sign(at + 1) == Some('-'));
            match tokens.sense(unit_at) {
                Sense::Small(unit @ 1..=9) if tokens.is_latin(unit_at) => {
                    Some((whole(tens + unit), unit_at + 1))
                }
                _ => Some((whole(tens), at + 1)),
            }
        }
        Sense::Shift(hundredths) => {
            let shift = Decimal::new(hundredths.into(), 2);
            if hundredths == 25 && matches!(tokens.sense(at + 1), Sense::Times(_)) {
                // "सवा लाख" is 1.25 lakh.
                return Some((Decimal::new(125, 2), at + 1));
            }
            if matches!(tokens.sense(at + 1), Sense::Shift(_)) {
                return None;
            }
            let (value, end) = small_number(tokens, at + 1, digits_value, false)?;
            let shifted = value.is_whole() && matches!(tokens.sense(end), Sense::Times(_));
            shifted.then_some((value.plus(shift)?, end))
        }
        _ => None,
    }
}

/// A number in digits, with every value it can have, and the token after it.
fn digits(tokens: Tokens<'_>, at: usize) -> Option<(Vec<Decimal>, usize)> {
    let mut groups = vec![at];
    let mut signs = Vec::new();
    let mut end = at + 1;
    while let Some(sign @ (',' | '.')) = tokens.joined_sign(end)
        && tokens.is_digits(end + 1)
    {
        signs.push(sign);
        groups.push(end + 1);
        end += 2;
        if groups.len() > 12 {
            return None;
        }
    }
    let lengths: Vec<usize> = groups
        .iter()
        .map(|&group| tokens.word(group).chars().count())
        .collect();
    let number = |places: usize| {
        let mut digits = 0_i128;
        let mut count = 0;
        for &group in &groups {
            for digit in tokens.word(group).chars() {
                count += 1;
                if count > WHOLE_DIGITS + PART_DIGITS {
                    return None;
                }
                digits = digits * 10 + i128::from(digit_value(digit)?);
            }
        }
        let fits = count - places <= WHOLE_DIGITS && places <= PART_DIGITS;
        fits.then(|| Some(Decimal::new(digits, u8::try_from(places).ok()?)))
            .flatten()
    };
    let last = *lengths.last()?;
    let dots = signs.iter().filter(|&&sign| sign == '.').count();
    let commas = signs.len() - dots;
    let readings = if dots == 0 && commas == 0 {
        // "5 000": one number with a space, or two.
        let next = tokens.gap(end) == Gap::Space && tokens.number(end).is_some_and(|(_, l)| l == 3);
        let plain = number(0)?;
        if next && lengths[0] <= 3 && !matches!(tokens.joined_sign(end + 1), Some('/' | '-' | ':'))
        {
            let (more, _) = tokens.number(end)?;
            let joined = plain.times(1000)?.plus(Decimal::new(more.into(), 0))?;
            return Some((vec![joined, plain], end));
        }
        vec![plain]
    } else if dots == 1 && signs.last() == Some(&'.') {
        let whole = &lengths[..lengths.len() - 1];
        if commas > 0 && !is_grouped(whole) {
            // "1,23.50": a digit or a sign is missing.
            return None;
        }
        let part = number(last)?;
        if commas == 0 && last == 3 && lengths[0] <= 3 {
            // "1.234" is 1234 in parts of Europe.
            vec![part, number(0)?]
        } else {
            vec![part]
        }
    } else if dots == 0 {
        if is_grouped(&lengths) {
            vec![number(0)?]
        } else if commas == 1 && last <= 2 {
            // "12,50" is 12.50 in parts of Europe.
            vec![number(last)?, number(0)?]
        } else {
            return None;
        }
    } else if commas == 1 && signs.last() == Some(&',') && last <= 2 {
        // "1.234,50"
        let western = lengths[1..lengths.len() - 1]
            .iter()
            .all(|&length| length == 3);
        if !western || lengths[0] > 3 {
            return None;
        }
        vec![number(last)?]
    } else {
        // "1.2.3"
        return None;
    };
    Some((readings, end))
}

/// 12,34,567 as in India, or 1,234,567.
fn is_grouped(lengths: &[usize]) -> bool {
    let [first, middle @ .., 3] = lengths else {
        return false;
    };
    (1..=3).contains(first)
        && (middle.iter().all(|&length| length == 3)
            || (*first <= 2 && middle.iter().all(|&length| length == 2)))
}
