//! Names of organisations, found by their legal form, their kind, "M/s" or a label.

use crate::lexicon::{Role, Sense};
use crate::tokens::{Gap, Tokens};
use crate::{Basis, Organisation, Reason, Watch};

/// Tokens of one name, signs included.
const LONGEST: usize = 20;
/// Words before the kind in a Hindi name.
const HINDI_WORDS: usize = 5;
/// Words of a name after "of".
const AFTER_OF: usize = 4;

pub(crate) fn find(
    tokens: Tokens<'_>,
    organisations: &mut Vec<Organisation>,
    watch: &mut Watch<'_>,
) -> Result<(), Reason> {
    let mut at = 0;
    // Names never reach back into the one before.
    let mut floor = 0;
    while at < tokens.len() {
        watch.step()?;
        let found = marked(tokens, at)
            .or_else(|| english(tokens, at))
            .or_else(|| hindi(tokens, at, floor));
        if let Some(name) = found {
            organisations.push(Organisation {
                span: tokens.span(name.from, name.end),
                basis: name.basis,
                sure: name.sure,
            });
            floor = name.end;
            at = name.end;
        } else {
            at += 1;
            // The rest of a run of capitals has the same end, and was looked at already.
            if starts_run(tokens, at - 1) && !is_marker(tokens, at - 1) {
                let end = run(tokens, at - 1).end;
                while at < end && !is_marker(tokens, at) && !tokens.is_hindi(at) {
                    at += 1;
                }
            }
        }
    }
    Ok(())
}

struct Name {
    from: usize,
    end: usize,
    basis: Basis,
    sure: bool,
}

fn is_marker(tokens: Tokens<'_>, at: usize) -> bool {
    matches!(
        tokens.role(at),
        Role::Firm | Role::Label | Role::KindOrLabel | Role::Sold
    ) || matches!(tokens.word(at), "M" | "m")
}

/// After "M/s", "मेसर्स", "Vendor:" and "Sold by:".
fn marked(tokens: Tokens<'_>, at: usize) -> Option<Name> {
    let slash = matches!(tokens.word(at), "M" | "m")
        && tokens.joined_sign(at + 1) == Some('/')
        && matches!(tokens.word(at + 2), "s" | "S");
    let (basis, mut from) = if slash {
        (Basis::FirmMark, at + 3)
    } else {
        match tokens.role(at) {
            Role::Firm => (Basis::FirmMark, at + 1),
            Role::Label | Role::KindOrLabel => {
                let mut next = at + 1;
                // "Company name", "कंपनी का नाम"
                next += usize::from(tokens.word(next) == "का");
                next += usize::from(tokens.role(next) == Role::Name);
                (Basis::Label, next)
            }
            Role::Sold if tokens.role(at + 1) == Role::By => (Basis::Label, at + 2),
            _ => return None,
        }
    };
    if basis == Basis::Label {
        // A label has a colon, and stands at the start of its line or cell.
        let starts = tokens.gap(at) >= Gap::Wide || tokens.role(at) == Role::Sold;
        if !starts || tokens.sign(from) != Some(':') {
            return None;
        }
        from += 1;
    } else {
        while matches!(tokens.sign(from), Some('.' | ',' | ':')) {
            from += 1;
        }
    }
    // The name can stand on the line below, or in the next column.
    let basis_or = |found: Name| Name {
        sure: found.basis == Basis::LegalForm,
        ..found
    };
    if starts_run(tokens, from) {
        if let Some(found) = named(tokens, from) {
            return Some(basis_or(found));
        }
        let end = run(tokens, from).end;
        return Some(Name {
            from,
            end,
            basis,
            sure: false,
        });
    }
    if !tokens.is_hindi(from) || is_hindi_stop(tokens, from) {
        return None;
    }
    let mut end = from + 1;
    let mut legal = false;
    while end < from + LONGEST && tokens.gap(end) <= Gap::Space {
        let dot = tokens.sign(end) == Some('.') && is_short(tokens, end - 1);
        let and = is_hindi_and(tokens, end) && tokens.is_hindi(end + 1);
        let word = (tokens.is_hindi(end) || tokens.is_capital(end)) && !is_hindi_stop(tokens, end);
        if !(dot || and || word) {
            break;
        }
        legal = tokens.role(end) == Role::LegalEnd;
        end += 1;
        if legal {
            break;
        }
    }
    Some(Name {
        from,
        end: without_dot(tokens, end),
        basis: if legal { Basis::LegalForm } else { basis },
        sure: legal,
    })
}

fn without_dot(tokens: Tokens<'_>, end: usize) -> usize {
    end - usize::from(tokens.sign(end - 1) == Some('.'))
}

/// Words that are written with a full stop: initials, "St.", "प्रा."
fn is_short(tokens: Tokens<'_>, at: usize) -> bool {
    let word = tokens.word(at);
    let initial = word.chars().count() == 1 && !tokens.is_digits(at);
    let hindi = tokens.is_hindi(at) && word.chars().count() <= 3;
    initial
        || hindi
        || matches!(tokens.role(at), Role::LegalStart | Role::LegalEnd)
        || matches!(
            word,
            "St" | "Dr" | "Smt" | "Sri" | "Co" | "CO" | "Mr" | "Bros" | "Corp" | "Dept" | "Govt"
        )
}

/// A run of words with capitals, as far as one name could go.
struct Run {
    end: usize,
    /// A Ministry or Department "of": the run can hold "and".
    office: bool,
    /// The token after the "of" that follows a kind.
    after_of: Option<usize>,
}

fn starts_run(tokens: Tokens<'_>, at: usize) -> bool {
    // "3M India Limited"
    let digit_name =
        tokens.is_digits(at) && tokens.is_capital(at + 1) && tokens.gap(at + 1) == Gap::None;
    (tokens.is_capital(at) || digit_name) && !matches!(tokens.role(at), Role::Lead)
}

fn is_kind(role: Role) -> bool {
    matches!(role, Role::Kind | Role::Office | Role::KindOrLabel)
}

fn is_legal(role: Role) -> bool {
    matches!(role, Role::LegalStart | Role::LegalEnd)
}

fn run(tokens: Tokens<'_>, from: usize) -> Run {
    let mut run = Run {
        end: from + 1,
        office: false,
        after_of: None,
    };
    while run.end < from + LONGEST {
        let at = run.end;
        let near = tokens.gap(at) <= Gap::Space;
        let next_near = tokens.gap(at + 1) <= Gap::Space;
        let role = tokens.role(at);
        // "Harbour Print" at the end of a line and "Private Limited" on the next.
        if tokens.gap(at) == Gap::Line && is_legal(role) && tokens.is_capital(at) {
            run.end += 1;
            continue;
        }
        if !near {
            break;
        }
        let small_legal = is_legal(role) && !matches!(tokens.word(at), "limited" | "private");
        if tokens.is_capital(at) || (small_legal && tokens.is_latin(at)) {
            run.end += 1;
            continue;
        }
        let next_capital = next_near && tokens.is_capital(at + 1);
        let step = match tokens.sign(at) {
            Some('&') if next_capital => 2,
            Some('-') if tokens.joined_sign(at).is_some() && next_capital => 2,
            Some('.') if tokens.gap(at) == Gap::None && next_near && is_short(tokens, at - 1) => {
                // "J.K. Cement", "Pvt. Ltd.", but not the end of a sentence after "Ltd."
                let ended = tokens.role(at - 1) == Role::LegalEnd;
                usize::from(
                    !ended
                        && (next_capital
                            || tokens
                                .sign(at + 1)
                                .is_some_and(|sign| "&(,)".contains(sign))),
                )
            }
            Some('.') if next_near && is_legal(tokens.role(at + 1)) && is_short(tokens, at - 1) => {
                1
            }
            Some('\'') if tokens.joined_sign(at).is_some() && tokens.word(at + 1) == "s" => 2,
            Some('\'') if tokens.joined_sign(at).is_some() && next_capital => 2,
            Some(',') if next_near && is_legal(tokens.role(at + 1)) => 1,
            Some('(') => bracket(tokens, at),
            Some(_) => 0,
            None if tokens.is_digits(at) => usize::from(next_near && is_legal(tokens.role(at + 1))),
            None => match tokens.sense(at) {
                Sense::And if next_capital => {
                    let partners = matches!(
                        tokens.word(at + 1),
                        "Sons" | "Co" | "Company" | "Associates" | "Brothers" | "Bros"
                    );
                    2 * usize::from(run.office || partners)
                }
                Sense::Of if run.after_of.is_none() && is_kind(tokens.role(at - 1)) => {
                    let the = usize::from(tokens.sense(at + 1) == Sense::The);
                    let name = at + 1 + the;
                    let named = tokens.is_capital(name)
                        && next_near
                        && tokens.gap(name) <= Gap::Space
                        && tokens.role(name) != Role::After;
                    if named {
                        run.after_of = Some(name);
                        run.office = tokens.role(at - 1) == Role::Office;
                        2 + the
                    } else {
                        0
                    }
                }
                _ => 0,
            },
        };
        if step == 0 {
            break;
        }
        run.end += step;
    }
    run
}

/// "(India)" or "(P)" inside a name. Gives the number of tokens.
fn bracket(tokens: Tokens<'_>, at: usize) -> usize {
    for length in 1..=3 {
        let near = tokens.gap(at + length) <= Gap::Space;
        if !near || !tokens.is_capital(at + length) {
            return 0;
        }
        if tokens.sign(at + length + 1) == Some(')') {
            // Only if the name goes on after it.
            let more = tokens.gap(at + length + 2) <= Gap::Space
                && (tokens.is_capital(at + length + 2) || is_legal(tokens.role(at + length + 2)));
            return if more { length + 2 } else { 0 };
        }
    }
    0
}

fn english(tokens: Tokens<'_>, at: usize) -> Option<Name> {
    if !starts_run(tokens, at) {
        return None;
    }
    let mut name = named(tokens, at)?;
    if name.basis != Basis::LegalForm {
        return Some(name);
    }
    // "between Harbour Print and City Broadband Ltd" and "Marks and Spencer Ltd" look the same.
    let after_and = at > 1 && tokens.sense(at - 1) == Sense::And && tokens.is_capital(at - 2);
    // The name could have started on the line before.
    let new_line = tokens.gap(at) == Gap::Line;
    let wrapped = new_line
        && at > 0
        && (tokens.is_letters(at - 1) || tokens.sign(at - 1) == Some('&'))
        && tokens.role(at - 1) != Role::Lead;
    // The first word of a sentence has a capital anyway: "Visit Harbour Print Ltd today".
    let sentence = (new_line || matches!(tokens.sign(at - 1), Some('.' | '!' | '?' | '।')))
        && tokens.gap(name.end) <= Gap::Space
        && !matches!(tokens.sign(name.end), Some(',' | '(' | '.' | '|'));
    let many_words = (at..name.end)
        .filter(|&word| tokens.is_letters(word))
        .count()
        > 8;
    // The next cell of a row: "02-04-26 Transfer Harbour Ltd".
    let after_number = at > 0 && tokens.is_digits(at - 1);
    name.sure = !(after_and || after_number || wrapped || sentence || many_words);
    Some(name)
}

/// The organisation at the start of a run of capitals.
fn named(tokens: Tokens<'_>, from: usize) -> Option<Name> {
    let run = run(tokens, from);
    // A real name word, and not only "Private" or "Public".
    let mut names = 0;
    let mut kind = None;
    for at in from..run.end {
        let role = tokens.role(at);
        match role {
            Role::LegalEnd => {
                let ordinary =
                    tokens.role(at + 1) == Role::After && tokens.gap(at + 1) <= Gap::Space;
                if ordinary {
                    return kind;
                }
                if names > 0 || kind.is_some() {
                    return Some(Name {
                        from,
                        end: at + 1,
                        basis: Basis::LegalForm,
                        sure: true,
                    });
                }
            }
            Role::LegalStart | Role::General | Role::After => {}
            _ if is_kind(role) => {
                let next = run
                    .after_of
                    .filter(|&name| name > at && (tokens.sense(at + 1) == Sense::Of));
                if let Some(name) = next {
                    kind = Some(Name {
                        from,
                        end: after_of(tokens, name, &run),
                        basis: Basis::KindWord,
                        sure: false,
                    });
                } else if names > 0 && kind.as_ref().is_none_or(|kind: &Name| kind.end == at) {
                    kind = Some(Name {
                        from,
                        end: at + 1,
                        basis: Basis::KindWord,
                        sure: false,
                    });
                }
            }
            _ if tokens.is_letters(at) && tokens.sense(at) == Sense::None => names += 1,
            // "May" and "One" can be names too, but not alone.
            _ => {}
        }
    }
    kind
}

/// The end of the name after "of".
fn after_of(tokens: Tokens<'_>, name: usize, run: &Run) -> usize {
    let mut words = 0;
    let mut end = name;
    while end < run.end {
        let role = tokens.role(end);
        let other = matches!(role, Role::After | Role::Lead) && tokens.is_capital(end);
        if other || (is_legal(role) && words > 0) {
            break;
        }
        words += usize::from(tokens.is_letters(end));
        if words > AFTER_OF && !run.office {
            break;
        }
        end += 1;
    }
    // Not "Ministry of Health and".
    while end > name + 1 && !tokens.is_capital(end - 1) {
        end -= 1;
    }
    end.max(name + 1)
}

fn is_hindi_and(tokens: Tokens<'_>, at: usize) -> bool {
    tokens.sign(at) == Some('&') || matches!(tokens.word(at), "एंड" | "एण्ड" | "एन्ड")
}

fn is_hindi_stop(tokens: Tokens<'_>, at: usize) -> bool {
    matches!(
        tokens.role(at),
        Role::Stop | Role::Lead | Role::Label | Role::Name | Role::Firm
    ) || tokens.sense(at) != Sense::None
}

/// Looks back from a Hindi word for a legal form or a kind of organisation.
fn hindi(tokens: Tokens<'_>, at: usize, floor: usize) -> Option<Name> {
    let role = tokens.role(at);
    if !tokens.is_hindi(at) || !(is_kind(role) || is_legal(role)) {
        return None;
    }
    // "लि" and "प्रा" are only legal forms with their full stop.
    let mut from = at;
    let mut words = 0;
    while from > floor && words < HINDI_WORDS && tokens.gap(from) <= Gap::Space {
        let back = from - 1;
        let short = tokens.sign(back) == Some('.')
            && back > floor
            && tokens.gap(back) == Gap::None
            && is_short(tokens, back - 1);
        let and = is_hindi_and(tokens, back) && back > floor;
        // "स्वास्थ्य एवं परिवार कल्याण मंत्रालय"
        let office = role == Role::Office
            && matches!(tokens.word(back), "एवं" | "व" | "तथा")
            && back > floor
            && tokens.is_hindi(back - 1)
            && !is_hindi_stop(tokens, back - 1);
        let hyphen = tokens.joined_sign(back) == Some('-') && back > floor;
        let word =
            (tokens.is_hindi(back) || tokens.is_capital(back)) && !is_hindi_stop(tokens, back);
        if !(short || and || office || hyphen || word) {
            break;
        }
        words += usize::from(word);
        from = back;
    }
    // A name does not start with a sign.
    while from < at && !tokens.is_letters(from) {
        from += 1;
    }

    // "स्टेट बैंक ऑफ इंडिया", "नगर निगम लिमिटेड"
    let mut end = at + 1;
    let mut legal = role == Role::LegalEnd;
    if tokens.word(end) == "ऑफ" && tokens.is_hindi(end + 1) && tokens.gap(end + 1) <= Gap::Space
    {
        end += 2;
    }
    loop {
        let dot = usize::from(tokens.sign(end) == Some('.') && is_short(tokens, end - 1));
        let next = end + dot;
        let next_role = tokens.role(next);
        let more = tokens.gap(end) <= Gap::Space
            && tokens.gap(next) <= Gap::Space
            && tokens.is_hindi(next)
            && (is_kind(next_role) || is_legal(next_role));
        if legal || !more || end > at + LONGEST {
            break;
        }
        end = next + 1;
        legal = next_role == Role::LegalEnd;
    }
    if role == Role::LegalStart && !legal {
        return None;
    }
    let of = end > at + 1 && tokens.word(at + 1) == "ऑफ";
    let named = (from..at).any(|word| tokens.is_letters(word) && !is_legal(tokens.role(word)));
    (named || of).then_some(Name {
        from,
        end,
        basis: if legal {
            Basis::LegalForm
        } else {
            Basis::KindWord
        },
        sure: false,
    })
}
