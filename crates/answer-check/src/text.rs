//! Splits text into words and values that can be compared, in English and Hindi.

/// What a number counts. Two values are the same only if this agrees too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Rupee,
    Dollar,
    Pound,
    Euro,
    Penny,
    Percent,
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
    Second,
    Kilometre,
    Metre,
    Centimetre,
    Kilogram,
    Gram,
    Litre,
    /// A time of day: morning, afternoon, or not said.
    Am,
    Pm,
    Clock,
    /// A day of the month with this number.
    Date(u8),
}

impl Unit {
    pub(crate) fn is_money(self) -> bool {
        matches!(
            self,
            Self::Rupee | Self::Dollar | Self::Pound | Self::Euro | Self::Penny
        )
    }

    pub(crate) fn is_duration(self) -> bool {
        matches!(
            self,
            Self::Year
                | Self::Month
                | Self::Week
                | Self::Day
                | Self::Hour
                | Self::Minute
                | Self::Second
        )
    }

    pub(crate) fn is_clock(self) -> bool {
        matches!(self, Self::Am | Self::Pm | Self::Clock)
    }

    pub(crate) fn is_length(self) -> bool {
        matches!(self, Self::Kilometre | Self::Metre | Self::Centimetre)
    }

    pub(crate) fn is_weight(self) -> bool {
        matches!(self, Self::Kilogram | Self::Gram)
    }

    /// Whether both can answer the same question, as "four years" and "eighteen months" can.
    pub(crate) fn rivals(self, other: Self) -> bool {
        self == other
            || (self.is_money() && other.is_money())
            || (self.is_duration() && other.is_duration())
            || (self.is_clock() && other.is_clock())
            || (self.is_length() && other.is_length())
            || (self.is_weight() && other.is_weight())
            || matches!((self, other), (Self::Date(_), Self::Date(_)))
    }

    pub(crate) fn same(self, other: Self) -> bool {
        self == other
            || (self.is_clock()
                && other.is_clock()
                && (self == Self::Clock || other == Self::Clock))
    }
}

/// A number in ten-thousandths, so that `0.5` is exact.
pub(crate) type Amount = i64;
pub(crate) const ONE: Amount = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Word {
        /// Small letters and one spelling.
        text: String,
        /// The part that stays the same in most of its forms.
        stem: String,
        /// Written with a capital letter, not at the start of a sentence. Or a code such as `E4`.
        name: bool,
    },
    Value {
        amount: Amount,
        unit: Option<Unit>,
    },
}

/// The text between two ends of a sentence, cut into clauses.
pub(crate) type Sentence = Vec<Vec<Token>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Script {
    Latin,
    Devanagari,
}

/// The script that most letters have, or `None` for a text of numbers only.
pub(crate) fn script(text: &str) -> Option<Script> {
    let (latin, devanagari) = text.chars().fold((0_usize, 0_usize), |(l, d), c| match c {
        '\u{900}'..='\u{97f}' => (l, d + 1),
        c if c.is_alphabetic() => (l + 1, d),
        _ => (l, d),
    });
    match (latin, devanagari) {
        (0, 0) => None,
        _ if devanagari >= latin => Some(Script::Devanagari),
        _ => Some(Script::Latin),
    }
}

/// Raw pieces before values are put together.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Word { text: String, name: bool },
    Number { amount: Amount, clock: bool },
    Sign(char),
}

/// Reads a text into sentences, clauses and tokens.
pub(crate) fn read(text: &str) -> Vec<Sentence> {
    sentences(text)
        .into_iter()
        .map(|sentence| clauses(&values(&pieces(sentence))))
        .filter(|sentence: &Sentence| !sentence.is_empty())
        .collect()
}

pub(crate) fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    for (at, c) in text.char_indices() {
        let next = at + c.len_utf8();
        let ends = match c {
            '।' | '?' | '!' | '\n' | '\u{965}' => true,
            // Not in `4.8`, `Dr. Rao` or `Rs. 500`.
            '.' => {
                bytes.get(next).is_none_or(u8::is_ascii_whitespace)
                    && !SHORT.contains(&last_word(&text[start..at]).to_lowercase().as_str())
            }
            _ => false,
        };
        if ends {
            found.push(&text[start..next]);
            start = next;
        }
    }
    found.push(&text[start..]);
    found.retain(|sentence| sentence.chars().any(char::is_alphanumeric));
    found
}

const SHORT: &[&str] = &["rs", "dr", "mr", "mrs", "ms", "st", "no", "डॉ", "श्री", "रु"];

fn last_word(text: &str) -> &str {
    text.rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("")
}

fn pieces(sentence: &str) -> Vec<Piece> {
    let chars: Vec<char> = sentence.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let mut first = true;
    while at < chars.len() {
        let c = chars[at];
        if digit(c).is_some() {
            let end = end_of_number(&chars, at);
            let tail_end = end_of_word(&chars, end);
            let tail: String = plain(&chars[end..tail_end]);
            let number = number(&chars[at..end]);
            // `21st` and `90cm` are numbers. `4B` and `7TX` are names.
            let ordinal = matches!(
                tail.as_str(),
                "st" | "nd" | "rd" | "th" | "वीं" | "वी" | "वां"
            );
            match number {
                Some((amount, clock)) if tail.is_empty() || ordinal || unit(&tail).is_some() => {
                    found.push(Piece::Number { amount, clock });
                    at = if ordinal { tail_end } else { end };
                }
                _ => {
                    found.push(Piece::Word {
                        text: plain(&chars[at..tail_end]),
                        name: true,
                    });
                    at = tail_end;
                }
            }
            first = false;
        } else if is_word(c) {
            let end = end_of_word(&chars, at);
            let text = plain(&chars[at..end]);
            let has_digit = chars[at..end].iter().any(|&c| digit(c).is_some());
            let capitals = chars[at..end].iter().filter(|c| c.is_uppercase()).count();
            if !text.is_empty() {
                found.push(Piece::Word {
                    name: has_digit || capitals > 1 || (capitals == 1 && !first),
                    text,
                });
            }
            first = false;
            at = end;
            // `Meera's` and `don't`.
            if matches!(chars.get(at), Some('\'' | '\u{2019}')) {
                let end = end_of_word(&chars, at + 1);
                let tail = plain(&chars[at + 1..end]);
                if tail == "t" {
                    found.push(Piece::Word {
                        text: "not".into(),
                        name: false,
                    });
                }
                if matches!(tail.as_str(), "t" | "s" | "re" | "ll" | "ve" | "d") {
                    at = end;
                }
            }
        } else {
            if !c.is_whitespace() {
                found.push(Piece::Sign(c));
            }
            at += 1;
        }
    }
    found
}

/// Small letters and one spelling, where Hindi allows several.
fn plain(word: &[char]) -> String {
    let mut chars: Vec<char> = Vec::with_capacity(word.len());
    for c in word.iter().flat_map(|c| c.to_lowercase()) {
        match c {
            // The dot under a letter is often left out, and so are the invisible joiners.
            '\u{93c}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}' => {}
            '\u{958}' => chars.push('क'),
            '\u{959}' => chars.push('ख'),
            '\u{95a}' => chars.push('ग'),
            '\u{95b}' => chars.push('ज'),
            '\u{95c}' => chars.push('ड'),
            '\u{95d}' => chars.push('ढ'),
            '\u{95e}' => chars.push('फ'),
            '\u{95f}' => chars.push('य'),
            // पाँच is also written पांच.
            '\u{901}' => chars.push('\u{902}'),
            c if digit(c).is_some() => chars.push(char::from(b'0' + digit(c).unwrap_or(0))),
            _ => {
                // सितम्बर is also written सितंबर, and हिन्दी as हिंदी.
                if let [.., nasal, '\u{94d}'] = chars[..]
                    && matches!(
                        (nasal, c),
                        ('म', 'प'..='भ') | ('न', 'त'..='ध') | ('ण', 'ट'..='ढ')
                    )
                {
                    chars.truncate(chars.len() - 2);
                    chars.push('\u{902}');
                }
                chars.push(c);
            }
        }
    }
    chars.into_iter().collect()
}

fn digit(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        '०'..='९' => u8::try_from(u32::from(c) - 0x966).ok(),
        _ => None,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '\u{900}'..='\u{963}' | '\u{971}'..='\u{97f}' | '\u{200c}' | '\u{200d}')
}

fn end_of_word(chars: &[char], start: usize) -> usize {
    chars[start..]
        .iter()
        .position(|&c| !is_word(c))
        .map_or(chars.len(), |length| start + length)
}

fn end_of_number(chars: &[char], start: usize) -> usize {
    let is_digit = |at: usize| chars.get(at).is_some_and(|&c| digit(c).is_some());
    let mut at = start;
    loop {
        match chars.get(at) {
            Some(&c) if digit(c).is_some() => at += 1,
            Some('.' | ':') if is_digit(at + 1) => at += 1,
            Some(',') if is_digit(at + 1) && is_digit(at + 2) => at += 1,
            _ => return at,
        }
    }
}

/// The value, and whether it is a time of day. `None` for what is not one number, such as `1.2.3`.
fn number(chars: &[char]) -> Option<(Amount, bool)> {
    let text: String = chars
        .iter()
        .filter(|&&c| c != ',')
        .map(|&c| digit(c).map_or(c, |d| char::from(b'0' + d)))
        .collect();
    if let Some((hours, minutes)) = text.split_once(':') {
        let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
        return (hours < 24 && minutes < 60 && text.len() <= 5)
            .then(|| (hours * ONE + minutes * 100, true));
    }
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let rest = rest.trim_end_matches('0');
    if rest.len() > 4 || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let part: i64 = format!("{rest:0<4}").parse().ok()?;
    Some((whole.checked_mul(ONE)?.checked_add(part)?, false))
}

/// Puts number words, multipliers and units together.
fn values(pieces: &[Piece]) -> Vec<Item> {
    let mut found: Vec<Item> = Vec::new();
    let mut at = 0;
    while at < pieces.len() {
        let Some((mut amount, clock, mut next, plain_one)) = number_at(pieces, at) else {
            found.push(match &pieces[at] {
                Piece::Word { text, name } => Item::Token(Token::Word {
                    text: text.clone(),
                    stem: stem(text),
                    name: *name,
                }),
                Piece::Sign(c) => Item::Sign(*c),
                Piece::Number { .. } => unreachable!("a number is always read as one"),
            });
            at += 1;
            continue;
        };
        while let Some(times) = word(pieces, next).and_then(multiplier) {
            amount = amount.saturating_mul(times);
            next += 1;
        }
        let mut named = None;
        // `1,000 US dollars`
        let skip = usize::from(matches!(
            word(pieces, next),
            Some("us" | "american" | "अमेरिकी" | "indian" | "भारतीय")
        ));
        if clock {
            named = Some(Unit::Clock);
        }
        if let Some(Piece::Sign('%')) = pieces.get(next) {
            named = Some(Unit::Percent);
            next += 1;
        } else if let Some(name) = word(pieces, next + skip) {
            if let Some(found) = unit(name) {
                named = Some(found);
                next += skip + 1;
            } else if let Some(month) = month(name).filter(|_| is_day(amount)) {
                named = Some(Unit::Date(month));
                next += 1;
            }
        }
        if named.is_none() {
            // `₹500`, `Rs. 500` and `April 5`
            named = match at.checked_sub(1).and_then(|before| pieces.get(before)) {
                Some(Piece::Sign('₹')) => Some(Unit::Rupee),
                Some(Piece::Sign('$')) => Some(Unit::Dollar),
                Some(Piece::Sign('£')) => Some(Unit::Pound),
                Some(Piece::Sign('€')) => Some(Unit::Euro),
                Some(Piece::Word { text, .. }) if matches!(text.as_str(), "rs" | "inr" | "रु") => {
                    Some(Unit::Rupee)
                }
                Some(Piece::Word { text, .. }) if is_day(amount) => month(text).map(Unit::Date),
                Some(Piece::Sign('.'))
                    if at >= 2 && matches!(word(pieces, at - 2), Some("rs" | "रु")) =>
                {
                    Some(Unit::Rupee)
                }
                _ => None,
            };
        }
        // "one" and "एक" mostly mean "a".
        if plain_one && named.is_none() {
            at = next;
            continue;
        }
        found.push(Item::Token(Token::Value {
            amount,
            unit: named,
        }));
        at = next;
    }
    share_units(&mut found);
    found
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Token(Token),
    Sign(char),
}

/// In "14 to 16 March" and "two or three days" the first number has the unit of the second.
fn share_units(items: &mut [Item]) {
    for at in (0..items.len()).rev() {
        let Item::Token(Token::Value { unit: None, amount }) = items[at] else {
            continue;
        };
        // "from 40 in 2024 to 46 pounds"
        if is_year(amount) {
            continue;
        }
        let joined = match items.get(at + 1) {
            Some(Item::Token(Token::Word { text, .. })) => {
                matches!(text.as_str(), "to" | "or" | "and" | "से" | "या" | "और")
            }
            Some(Item::Sign(c)) => matches!(c, '-' | '\u{2013}'),
            _ => false,
        };
        if let Some(Item::Token(Token::Value { unit: shared, .. })) = items.get(at + 2).cloned()
            && joined
            && let Item::Token(Token::Value { unit, .. }) = &mut items[at]
        {
            *unit = shared;
        }
    }
}

fn clauses(items: &[Item]) -> Sentence {
    let mut found: Sentence = vec![Vec::new()];
    for (at, item) in items.iter().enumerate() {
        let cut = match item {
            Item::Sign(c) => matches!(c, ',' | ';' | ':' | '(' | ')' | '\u{2014}'),
            Item::Token(Token::Word { text, .. }) => {
                let range = matches!(
                    (at.checked_sub(1).map(|b| &items[b]), items.get(at + 1)),
                    (
                        Some(Item::Token(Token::Value { unit: a, .. })),
                        Some(Item::Token(Token::Value { unit: b, .. }))
                    ) if a == b && a.is_some_and(Unit::is_clock)
                );
                !range && BREAKS.contains(&text.as_str())
            }
            Item::Token(Token::Value { .. }) => false,
        };
        if cut {
            found.push(Vec::new());
        }
        if let (Item::Token(token), Some(last)) = (item, found.last_mut()) {
            last.push(token.clone());
        }
    }
    found.retain(|clause| !clause.is_empty());
    found
}

const BREAKS: &[&str] = &[
    "and",
    "but",
    "while",
    "whereas",
    "because",
    "so",
    "then",
    "और",
    "लेकिन",
    "परंतु",
    "जबकि",
    "क्योंकि",
    "इसलिए",
    "तो",
    "फिर",
];

fn word(pieces: &[Piece], at: usize) -> Option<&str> {
    match pieces.get(at)? {
        Piece::Word { text, .. } => Some(text),
        _ => None,
    }
}

/// A number at this place: its amount, whether it is a time, what comes next, and whether it is a bare "one".
fn number_at(pieces: &[Piece], at: usize) -> Option<(Amount, bool, usize, bool)> {
    match &pieces[at] {
        Piece::Number { amount, clock } => Some((*amount, *clock, at + 1, false)),
        Piece::Word { text, .. } => {
            let first = number_word(text)?;
            let mut next = at + 1;
            let mut sum = first;
            if (20..100).contains(&first) && first % 10 == 0 {
                let after = next + usize::from(pieces.get(next) == Some(&Piece::Sign('-')));
                if let Some(rest) = word(pieces, after)
                    .and_then(number_word)
                    .filter(|n| (1..10).contains(n))
                {
                    sum += rest;
                    next = after + 1;
                }
            }
            Some((sum * ONE, false, next, first == 1))
        }
        Piece::Sign(_) => None,
    }
}

fn is_year(amount: Amount) -> bool {
    amount % ONE == 0 && (1_900 * ONE..2_100 * ONE).contains(&amount)
}

fn is_day(amount: Amount) -> bool {
    amount % ONE == 0 && (ONE..=31 * ONE).contains(&amount)
}

fn number_word(word: &str) -> Option<i64> {
    const ENGLISH: [&str; 21] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    const HINDI: [&str; 21] = [
        "शून्य",
        "एक",
        "दो",
        "तीन",
        "चार",
        "पांच",
        "छह",
        "सात",
        "आठ",
        "नौ",
        "दस",
        "ग्यारह",
        "बारह",
        "तेरह",
        "चौदह",
        "पंद्रह",
        "सोलह",
        "सत्रह",
        "अठारह",
        "उन्नीस",
        "बीस",
    ];
    let small = |list: &[&str]| list.iter().position(|w| *w == word);
    if let Some(n) = small(&ENGLISH).or_else(|| small(&HINDI)) {
        return i64::try_from(n).ok();
    }
    Some(match word {
        "छः" | "छ" => 6,
        "thirty" | "तीस" => 30,
        "forty" | "चालीस" => 40,
        "fifty" | "पचास" => 50,
        "sixty" | "साठ" => 60,
        "seventy" | "सत्तर" => 70,
        "eighty" | "अस्सी" => 80,
        "ninety" | "नब्बे" => 90,
        "चौबीस" => 24,
        "पच्चीस" => 25,
        _ => return None,
    })
}

fn multiplier(word: &str) -> Option<i64> {
    Some(match word {
        "hundred" | "सौ" => 100,
        "thousand" | "हजार" => 1_000,
        "lakh" | "lakhs" | "लाख" => 100_000,
        "million" => 1_000_000,
        "crore" | "crores" | "करोड" => 10_000_000,
        _ => return None,
    })
}

pub(crate) fn unit(word: &str) -> Option<Unit> {
    Some(match word {
        "rupee" | "rupees" | "rs" | "inr" | "रुपये" | "रुपए" | "रुपया" | "रुपयों" | "रूपये" | "रु" => {
            Unit::Rupee
        }
        "dollar" | "dollars" | "usd" | "डॉलर" => Unit::Dollar,
        "pound" | "pounds" | "gbp" | "पाउंड" => Unit::Pound,
        "euro" | "euros" | "eur" | "यूरो" => Unit::Euro,
        "pence" | "penny" | "पेंस" => Unit::Penny,
        "percent" | "प्रतिशत" | "फीसदी" => Unit::Percent,
        "year" | "years" | "साल" | "सालों" | "वर्ष" | "वर्षों" => {
            Unit::Year
        }
        "month" | "months" | "महीने" | "महीना" | "महीनों" | "माह" => {
            Unit::Month
        }
        "week" | "weeks" | "हफ्ते" | "हफ्ता" | "हफ्तों" | "सप्ताह" => {
            Unit::Week
        }
        "day" | "days" | "दिन" | "दिनों" => Unit::Day,
        "hour" | "hours" | "घंटे" | "घंटा" | "घंटों" => Unit::Hour,
        "minute" | "minutes" | "मिनट" | "मिनटों" => Unit::Minute,
        "second" | "seconds" | "सेकंड" => Unit::Second,
        "km" | "kilometre" | "kilometres" | "kilometer" | "kilometers" | "किलोमीटर" | "किमी" => {
            Unit::Kilometre
        }
        "m" | "metre" | "metres" | "meter" | "meters" | "मीटर" => Unit::Metre,
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" | "सेंटीमीटर" => {
            Unit::Centimetre
        }
        "kg" | "kilo" | "kilos" | "kilogram" | "kilograms" | "किलो" | "किलोग्राम" => {
            Unit::Kilogram
        }
        "g" | "gram" | "grams" | "ग्राम" => Unit::Gram,
        "litre" | "litres" | "liter" | "liters" | "लीटर" => Unit::Litre,
        "am" => Unit::Am,
        "pm" => Unit::Pm,
        "बजे" | "बजकर" => Unit::Clock,
        _ => return None,
    })
}

pub(crate) fn month(word: &str) -> Option<u8> {
    Some(match word {
        "january" | "jan" | "जनवरी" => 1,
        "february" | "feb" | "फरवरी" => 2,
        "march" | "mar" | "मार्च" => 3,
        "april" | "apr" | "अप्रैल" => 4,
        "may" | "मई" => 5,
        "june" | "jun" | "जून" => 6,
        "july" | "jul" | "जुलाई" => 7,
        "august" | "aug" | "अगस्त" => 8,
        "september" | "sept" | "sep" | "सितंबर" => 9,
        "october" | "oct" | "अक्टूबर" | "अक्तूबर" => 10,
        "november" | "nov" | "नवंबर" => 11,
        "december" | "dec" | "दिसंबर" => 12,
        _ => return None,
    })
}

pub(crate) fn weekday(word: &str) -> Option<u8> {
    Some(match word {
        "monday" | "सोमवार" => 1,
        "tuesday" | "मंगलवार" => 2,
        "wednesday" | "बुधवार" => 3,
        "thursday" | "गुरुवार" | "बृहस्पतिवार" => 4,
        "friday" | "शुक्रवार" => 5,
        "saturday" | "शनिवार" => 6,
        "sunday" | "रविवार" => 7,
        _ => return None,
    })
}

/// The part of a word that stays the same in its common forms. It only has to be the same for both
/// sides, so it need not be a real word.
pub(crate) fn stem(word: &str) -> String {
    const ENGLISH: &[&str] = &["ings", "ing", "ied", "ies", "ed", "es", "s", "e", "y"];
    const HINDI: &[&str] = &[
        "ियों",
        "ियां",
        "ाओं",
        "ाएं",
        "ाना",
        "ाने",
        "ेंगे",
        "ेंगी",
        "ेगा",
        "ेगी",
        "ूंगा",
        "ने",
        "ना",
        "नी",
        "ता",
        "ते",
        "ती",
        "कर",
        "ों",
        "ें",
        "ां",
        "ीं",
        "ो",
        "े",
        "ा",
        "ी",
        "ि",
        "ं",
        "ए",
        "ई",
    ];
    let devanagari = word.chars().next().is_some_and(|c| c > '\u{900}');
    let (endings, least) = if devanagari { (HINDI, 2) } else { (ENGLISH, 3) };
    for ending in endings {
        if let Some(rest) = word.strip_suffix(ending)
            && rest.chars().count() >= least
        {
            // "stopped" and "stop"
            let mut chars: Vec<char> = rest.chars().collect();
            if !devanagari
                && ending.len() > 1
                && let [.., a, b] = chars[..]
                && a == b
                && chars.len() > 3
                && !"aeiosl".contains(b)
            {
                chars.pop();
            }
            return chars.into_iter().collect();
        }
    }
    word.to_owned()
}
