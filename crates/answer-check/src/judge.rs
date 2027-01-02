//! The rules.

use std::cell::{LazyCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::text::{
    Amount, Script, Sentence, Token, Unit, month, read, script, sentences, stem, weekday,
};
use crate::words::{COMMON, COMPANY, EVENTS, EXACT, GROUPS, NOT, ORDERS};
use crate::{
    MAX_ANSWER_BYTES, MAX_CITED, MAX_PASSAGE_BYTES, MAX_QUESTION_BYTES, Outcome, Reason, Request,
};

/// Checks an answer. The first fault that is found is the reason.
#[must_use]
pub fn check(request: &Request<'_>) -> Outcome {
    match judge(request) {
        Ok(()) => Outcome::Supported,
        Err(reason) => Outcome::NotEnough(reason),
    }
}

/// A cited passage, without the sentences that speak to the AI.
struct Source {
    title: Vec<Token>,
    sentences: Vec<Sentence>,
    orders: Vec<Sentence>,
}

impl Source {
    fn tokens(&self) -> impl Iterator<Item = &Token> {
        self.sentences.iter().flatten().flatten()
    }

    fn all(&self) -> impl Iterator<Item = &Token> {
        self.title.iter().chain(self.tokens())
    }
}

fn judge(request: &Request<'_>) -> Result<(), Reason> {
    let Request {
        question,
        answer,
        cited,
        passages,
    } = *request;
    if question.len() > MAX_QUESTION_BYTES
        || answer.len() > MAX_ANSWER_BYTES
        || cited.len() > MAX_CITED
    {
        return Err(Reason::TooLong);
    }
    if !answer.chars().any(char::is_alphanumeric) {
        return Err(Reason::Empty);
    }
    if cited.is_empty() {
        return Err(Reason::NoCitation);
    }
    let mut chosen = Vec::new();
    for number in cited.iter().collect::<BTreeSet<_>>() {
        let mut found = passages.iter().filter(|passage| passage.number == *number);
        let passage = found.next().ok_or(Reason::UnknownCitation)?;
        // Two passages with one number: nobody can tell which one was meant.
        if found.next().is_some() {
            return Err(Reason::UnknownCitation);
        }
        if passage.text.len() + passage.title.len() > MAX_PASSAGE_BYTES {
            return Err(Reason::TooLong);
        }
        chosen.push(passage);
    }
    let lower = answer.to_lowercase();
    if ["://", "www.", "](", "![", "</", "/>"]
        .iter()
        .any(|sign| lower.contains(sign))
    {
        return Err(Reason::Link);
    }

    // Words of two languages cannot be compared, so such answers are not checked further.
    let language = script(question).ok_or(Reason::QuestionNotCovered)?;
    if script(answer).is_some_and(|found| found != language) {
        return Err(Reason::OtherLanguage);
    }
    let sources: Vec<Source> = chosen
        .iter()
        .filter(|passage| script(passage.text) == Some(language))
        .map(|passage| source(passage.title, passage.text))
        .collect();
    if sources.is_empty() {
        return Err(Reason::OtherLanguage);
    }

    let asked = Question::read(question);
    let answer: Vec<Sentence> = read(answer);
    grounded(&asked, &answer, &sources)?;
    covered(&asked, &sources)?;
    right_kind(&asked, &answer, &sources, language)?;
    in_one_place(&asked, &answer, &sources)?;
    let index = Index::new(&sources);
    best_fit(&asked, &answer, &sources, &index)?;
    same_direction(&asked, &answer, &index)
}

fn source(title: &str, text: &str) -> Source {
    let mut source = Source {
        title: read(title).into_iter().flatten().flatten().collect(),
        sentences: Vec::new(),
        orders: Vec::new(),
    };
    for sentence in sentences(text) {
        let read = read(sentence);
        let words: Vec<&str> = read
            .iter()
            .flatten()
            .flatten()
            .map(|token| match token {
                Token::Word { text, .. } => text.as_str(),
                Token::Value { .. } => "",
            })
            .collect();
        let order = ORDERS
            .iter()
            .any(|order| words.windows(order.len()).any(|part| part == *order));
        if order {
            source.orders.extend(read);
        } else {
            source.sentences.extend(read);
        }
    }
    source
}

/// What a question wants to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    Money,
    Duration,
    When,
    Clock,
    Length,
    Weight,
    Percent,
    Count,
    Identifier,
    Person,
    Company,
    Reason,
}

struct Question {
    tokens: Vec<Token>,
    needs: Vec<Need>,
    /// What is counted in "how many sacks".
    counted: Option<String>,
    /// The unit in "how many litres".
    unit: Option<Unit>,
    /// Asks how much two values differ.
    difference: bool,
    /// Asks for a total, so a part is a wrong answer.
    total: bool,
    /// Can be answered with yes or no.
    yes_no: bool,
    /// Asks about something that is over or was changed.
    earlier: bool,
}

impl Question {
    fn read(text: &str) -> Self {
        let tokens: Vec<Token> = read(text).into_iter().flatten().flatten().collect();
        let words: Vec<&str> = tokens
            .iter()
            .map(|token| match token {
                Token::Word { text, .. } => text.as_str(),
                Token::Value { .. } => "",
            })
            .collect();
        let has = |list: &[&str]| words.iter().any(|word| list.contains(word));
        let pair = |a: &str, b: &[&str]| {
            words
                .windows(2)
                .any(|two| two[0] == a && b.contains(&two[1]))
        };
        let how_many = ["कितना", "कितनी", "कितने"];
        let after_how_many = words
            .iter()
            .position(|word| how_many.contains(word))
            .or_else(|| {
                words
                    .windows(2)
                    .position(|two| two == ["how", "many"])
                    .map(|at| at + 1)
            })
            .map(|at| &words[at + 1..]);

        let difference = pair("how", &["many", "much"])
            && has(&["more", "less", "fewer", "lose", "save", "saved", "lost"])
            || words.windows(3).any(|three| three == ["by", "how", "much"])
            || has(&["difference"])
            || has(&how_many) && has(&["ज्यादा", "अधिक", "कम", "बचे", "बचा", "बची", "अंतर", "घटा"]);

        let mut needs = Vec::new();
        let mut counted = None;
        let mut unit = None;
        if has(&["why", "क्यों"]) {
            needs.push(Need::Reason);
        }
        if has(&[
            "who",
            "whom",
            "whose",
            "किसने",
            "किसके",
            "किससे",
            "किसका",
            "किसकी",
        ]) || pair("कौन", &["है", "करेगा"])
        {
            needs.push(Need::Person);
        }
        if has(&["which", "what", "कौन", "किस"]) && has(&["company", "firm", "कंपनी"])
        {
            needs.push(Need::Company);
        }
        if has(&["phone", "telephone", "number", "नंबर", "संख्या"])
            && (words.first() == Some(&"what") || has(&["क्या"]))
        {
            needs.push(Need::Identifier);
        }
        let first = after_how_many
            .and_then(|rest| rest.first())
            .copied()
            .unwrap_or("");
        if pair("what", &["time"]) || first == "बजे" {
            needs.push(Need::Clock);
        } else if has(&["when", "कब"])
            || pair("which", &["day", "date"])
            || pair("what", &["date"])
            || has(&["तारीख"]) && has(&["किस", "क्या", "किन"])
        {
            needs.push(Need::When);
        }
        let money = [
            "cost",
            "costs",
            "price",
            "fee",
            "pay",
            "pays",
            "charge",
            "rent",
            "premium",
            "paid",
            "खर्च",
            "कीमत",
            "दाम",
            "किराया",
            "फीस",
            "शुल्क",
            "जुर्माना",
            "पैसा",
            "पैसे",
            "रुपये",
        ];
        let how_much = pair("how", &["much"]) || has(&["what", "कितना", "कितनी", "कितने"]);
        if pair("how", &["long", "quickly", "soon"])
            || ["साल", "समय", "देर", "दिन", "महीने", "घंटे"].contains(&first)
        {
            needs.push(Need::Duration);
        } else if pair("how", &["far"]) {
            needs.push(Need::Length);
        } else if has(&["weigh", "weight", "वजन"]) {
            needs.push(Need::Weight);
        } else if has(&["interest", "ब्याज"]) {
            needs.push(Need::Percent);
        } else if how_much
            && has(&money)
            && !(has(&["हर"]) && has(&["बढता", "बढेगा"]))
            && (!needs.contains(&Need::Person) || pair("how", &["much"]))
        {
            needs.push(Need::Money);
        } else if pair("how", &["much"]) {
            needs.push(Need::Count);
        } else if let Some(rest) = after_how_many
            && !needs.contains(&Need::Clock)
        {
            unit = rest.first().and_then(|word| crate::text::unit(word));
            counted = rest
                .iter()
                .take_while(|word| crate::text::unit(word).is_none())
                .find(|word| !word.is_empty() && !COMMON.contains(word))
                .map(|word| (*word).to_owned());
            needs.push(Need::Count);
        }
        let yes_no = matches!(
            words.first(),
            Some(
                &("do"
                    | "does"
                    | "did"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "can"
                    | "will"
                    | "has"
                    | "have"
                    | "क्या")
            )
        );
        Self {
            needs,
            counted,
            unit,
            difference,
            total: tokens.iter().any(is_total),
            yes_no,
            earlier: has(&[
                "was",
                "were",
                "did",
                "before",
                "old",
                "previous",
                "था",
                "थे",
                "थी",
                "पहले",
                "पुराना",
                "पुरानी",
            ]),
            tokens,
        }
    }
}

fn is_total(token: &Token) -> bool {
    matches!(token, Token::Word { text, .. } if text == "total" || text == "कुल")
}

/// Every form a word can stand for: its stem and the stems of its group.
fn forms(word: &str) -> BTreeSet<String> {
    static STEMS: OnceLock<Vec<BTreeSet<String>>> = OnceLock::new();
    let stems = STEMS.get_or_init(|| {
        let group = |group: &&[&str]| group.iter().map(|word| stem(word)).collect();
        GROUPS.iter().map(group).collect()
    });
    let own = stem(word);
    let mut found: BTreeSet<String> = stems
        .iter()
        .filter(|group| group.contains(&own))
        .flatten()
        .cloned()
        .collect();
    found.insert(own);
    found
}

/// Whether two words are forms of one. Long words may end differently.
fn alike(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let shared = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let (short, long) = {
        let (x, y) = (a.chars().count(), b.chars().count());
        (x.min(y), x.max(y))
    };
    let least = if a.starts_with(|c| c > '\u{900}') {
        3
    } else {
        4
    };
    shared == short && short >= least && long - short <= 3
}

/// A word that is looked for, with everything that counts as the same.
struct Wanted {
    forms: BTreeSet<String>,
    month: Option<u8>,
    /// An amount of money tells a cost.
    cost: bool,
}

impl Wanted {
    fn new(word: &str) -> Self {
        let forms = forms(word);
        Self {
            month: month(word),
            cost: forms.contains(&stem("cost")) || forms.contains(&stem("खर्च")),
            forms,
        }
    }

    fn is(&self, token: &Token) -> bool {
        match token {
            Token::Word { stem, .. } => self.forms.iter().any(|form| alike(form, stem)),
            Token::Value {
                unit: Some(Unit::Date(day)),
                ..
            } => self.month == Some(*day),
            Token::Value {
                unit: Some(unit), ..
            } => self.cost && unit.is_money(),
            Token::Value { .. } => false,
        }
    }
}

fn mentions<'a>(tokens: impl IntoIterator<Item = &'a Token>, word: &str) -> bool {
    let wanted = Wanted::new(word);
    tokens.into_iter().any(|token| wanted.is(token))
}

/// Whether a name is there, letter by letter.
fn names<'a>(tokens: impl IntoIterator<Item = &'a Token>, name: &str) -> bool {
    tokens.into_iter().any(|token| match token {
        Token::Word { text, .. } => {
            text == name || same_day(text, name) || (text.len() > 4 && stem(text) == stem(name))
        }
        Token::Value {
            unit: Some(Unit::Date(day)),
            ..
        } => month(name) == Some(*day),
        Token::Value { .. } => false,
    })
}

fn same_day(a: &str, b: &str) -> bool {
    (weekday(a).is_some() && weekday(a) == weekday(b))
        || (month(a).is_some() && month(a) == month(b))
}

fn holds<'a>(
    tokens: impl IntoIterator<Item = &'a Token>,
    amount: Amount,
    unit: Option<Unit>,
) -> bool {
    tokens.into_iter().any(|token| match token {
        Token::Value { amount: a, unit: u } => {
            *a == amount
                && match (unit, u) {
                    (None, _) => true,
                    (Some(wanted), Some(found)) => wanted.same(*found),
                    (Some(_), None) => false,
                }
        }
        Token::Word { .. } => false,
    })
}

fn is_name(text: &str, name: bool) -> bool {
    (name && !COMMON.contains(&text))
        || month(text).is_some() && text != "may" && text != "mar"
        || weekday(text).is_some()
}

fn is_common(text: &str) -> bool {
    COMMON.contains(&text) || NOT.contains(&text) || crate::text::unit(text).is_some()
}

/// Names, numbers, dates and amounts of the answer must be in the passages, and most other words too.
fn grounded(asked: &Question, answer: &[Sentence], sources: &[Source]) -> Result<(), Reason> {
    let all = || sources.iter().flat_map(Source::all);
    let evidence = || sources.iter().flat_map(Source::tokens);
    let in_order = |token: &Token| {
        sources
            .iter()
            .flat_map(|s| s.orders.iter().flatten().flatten())
            .any(|t| t == token)
    };
    let (mut known, mut unknown) = (0, 0);
    for token in answer.iter().flatten().flatten() {
        match token {
            Token::Value { amount, unit } => {
                if holds(evidence(), *amount, *unit)
                    || holds(&asked.tokens, *amount, *unit) && holds(all(), *amount, *unit)
                    || asked.difference && worked_out(*amount, *unit, answer, sources)
                {
                    continue;
                }
                return Err(if in_order(token) {
                    Reason::OnlyInOrder
                } else {
                    Reason::ValueNotInPassage
                });
            }
            Token::Word { text, name, .. } if is_name(text, *name) => {
                // The first word of the document's own title is not marked as a name there.
                if names(all(), text) || mentions(all(), text) {
                    continue;
                }
                return Err(if in_order(token) {
                    Reason::OnlyInOrder
                } else {
                    Reason::NameNotInPassage
                });
            }
            Token::Word { text, .. } if is_common(text) => {}
            Token::Word { text, .. } => {
                if mentions(all(), text) {
                    known += 1;
                } else if EXACT.contains(&text.as_str()) {
                    return Err(Reason::WordsNotInPassage);
                } else if !mentions(&asked.tokens, text) {
                    unknown += 1;
                }
            }
        }
    }
    if unknown > 0 && unknown * 4 > known {
        return Err(Reason::WordsNotInPassage);
    }
    Ok(())
}

/// Whether an amount is the difference of two others in the answer that the passages hold.
fn worked_out(amount: Amount, unit: Option<Unit>, answer: &[Sentence], sources: &[Source]) -> bool {
    let held: Vec<(Amount, Option<Unit>)> = answer
        .iter()
        .flatten()
        .flatten()
        .filter_map(|token| match token {
            Token::Value { amount, unit }
                if holds(sources.iter().flat_map(Source::tokens), *amount, *unit) =>
            {
                Some((*amount, *unit))
            }
            _ => None,
        })
        .collect();
    held.iter().any(|(a, one)| {
        held.iter().any(|(b, two)| {
            let units = [unit, *one, *two];
            let mut named = units.iter().flatten();
            let first = named.next();
            a - b == amount && amount > 0 && named.all(|other| Some(other) == first)
        })
    })
}

/// The passages must speak about what was asked.
fn covered(asked: &Question, sources: &[Source]) -> Result<(), Reason> {
    let all = || sources.iter().flat_map(Source::all);
    let evidence = || sources.iter().flat_map(Source::tokens);
    let (mut known, mut unknown) = (0, 0);
    for token in &asked.tokens {
        match token {
            Token::Value { amount, unit } => {
                if !holds(all(), *amount, *unit) {
                    return Err(Reason::QuestionNotCovered);
                }
            }
            Token::Word { text, name, .. } if is_name(text, *name) => {
                if !names(all(), text) && !mentions(all(), text) {
                    return Err(Reason::QuestionNotCovered);
                }
            }
            Token::Word { text, .. } if EXACT.contains(&text.as_str()) || is_total(token) => {
                if !names(all(), text) {
                    return Err(Reason::QuestionNotCovered);
                }
            }
            Token::Word { text, .. } if is_common(text) => {}
            Token::Word { text, .. } => {
                // A word that only the title has says what the document is about, but not that it answers.
                if mentions(evidence(), text) {
                    known += 1;
                } else if !mentions(all(), text) {
                    unknown += 1;
                }
            }
        }
    }
    if unknown > 0 && unknown >= known {
        return Err(Reason::QuestionNotCovered);
    }
    // "What did the meeting in April decide?" is not answered by the minutes of March.
    let months = |tokens: &[Token]| -> BTreeSet<u8> {
        tokens
            .iter()
            .filter_map(|token| match token {
                Token::Word { text, .. } => month(text),
                Token::Value {
                    unit: Some(Unit::Date(month)),
                    ..
                } => Some(*month),
                Token::Value { .. } => None,
            })
            .collect()
    };
    let event = asked
        .tokens
        .iter()
        .any(|token| matches!(token, Token::Word { text, .. } if EVENTS.contains(&text.as_str())));
    let wanted = months(&asked.tokens);
    if event
        && !wanted.is_empty()
        && sources.iter().all(|source| {
            let own = months(&source.title);
            !own.is_empty() && own.is_disjoint(&wanted)
        })
    {
        return Err(Reason::QuestionNotCovered);
    }
    Ok(())
}

/// An answer that only repeats the question says nothing.
fn repeats(asked: &Question, answer: &[Sentence]) -> bool {
    !asked.yes_no
        && answer.iter().flatten().flatten().all(|token| match token {
            Token::Word { text, .. } => {
                is_common(text) && !NOT.contains(&text.as_str()) || names(&asked.tokens, text)
            }
            Token::Value { amount, unit } => holds(&asked.tokens, *amount, *unit),
        })
}

/// "When" wants a date or a time, "how much" an amount, and so on.
fn right_kind(
    asked: &Question,
    answer: &[Sentence],
    sources: &[Source],
    language: Script,
) -> Result<(), Reason> {
    let tokens: Vec<&Token> = answer.iter().flatten().flatten().collect();
    // A bare number takes the unit that it has in the passage.
    let value = |fits: &dyn Fn(Unit) -> bool| {
        tokens.iter().any(|token| match token {
            Token::Value { unit: Some(unit), .. } => fits(*unit),
            Token::Value { amount, unit: None } => {
                sources.iter().flat_map(Source::tokens).any(|token| {
                    matches!(token, Token::Value { amount: a, unit: Some(unit) } if a == amount && fits(*unit))
                })
            }
            Token::Word { .. } => false,
        })
    };
    let word = |list: &[&str]| {
        tokens
            .iter()
            .any(|token| matches!(token, Token::Word { text, .. } if list.contains(&text.as_str())))
    };
    if repeats(asked, answer) {
        return Err(Reason::WrongKind);
    }
    for need in &asked.needs {
        let met = match need {
            Need::Money => value(&Unit::is_money) || word(&["free", "मुफ्त"]),
            Need::Duration => value(&Unit::is_duration),
            Need::Clock => value(&Unit::is_clock),
            Need::Length => value(&Unit::is_length),
            Need::Weight => value(&Unit::is_weight),
            Need::Percent => value(&|unit| unit == Unit::Percent),
            Need::When => {
                value(&|unit| {
                    unit.is_clock() || unit.is_duration() || matches!(unit, Unit::Date(_))
                }) || word(&[
                    "morning",
                    "evening",
                    "night",
                    "noon",
                    "सुबह",
                    "शाम",
                    "रात",
                    "दोपहर",
                ]) || tokens.iter().any(
                    |token| matches!(token, Token::Word { text, .. } if weekday(text).is_some()),
                )
            }
            Need::Count => tokens
                .iter()
                .any(|token| matches!(token, Token::Value { .. })),
            Need::Identifier => tokens.iter().any(|token| match token {
                Token::Value { amount, unit: None } => {
                    // The word "number" must stand near it in the passage.
                    sources
                        .iter()
                        .flat_map(|source| &source.sentences)
                        .any(|sentence| {
                            holds(sentence.iter().flatten(), *amount, None)
                                && ["number", "phone", "नंबर", "संख्या", "क्रमांक"]
                                    .iter()
                                    .any(|word| names(sentence.iter().flatten(), word))
                        })
                }
                Token::Word { text, .. } => text.chars().any(|c| c.is_ascii_digit()),
                Token::Value { .. } => false,
            }),
            // Hindi has no capital letters, so a name cannot be seen there.
            Need::Person | Need::Company => {
                (if *need == Need::Person {
                    language == Script::Devanagari
                } else {
                    let all = || sources.iter().flat_map(Source::all);
                    language == Script::Devanagari && COMPANY.iter().any(|word| names(all(), word))
                }) || tokens.iter().enumerate().any(|(at, token)| {
                    matches!(token, Token::Word { text, name, .. } if (*name || at == 0)
                            && !is_common(text)
                            // Not the "CR" of a policy number.
                            && text.chars().count() > 2
                            && !text.chars().any(|c| c.is_ascii_digit())
                            && is_proper(text, *name, sources))
                })
            }
            Need::Reason => {
                asked.needs.len() == 1
                    || word(&[
                        "because",
                        "since",
                        "as",
                        "due",
                        "so",
                        "क्योंकि",
                        "इसलिए",
                        "कारण",
                        "दौरान",
                        "वजह",
                        "चूंकि",
                    ])
            }
        };
        if !met {
            return Err(Reason::WrongKind);
        }
    }
    if asked.difference {
        let shown = tokens.iter().any(|token| match token {
            Token::Value { amount, unit } => worked_out(*amount, *unit, answer, sources),
            Token::Word { .. } => false,
        });
        if !shown {
            return Err(Reason::NotWorkedOut);
        }
    }
    Ok(())
}

/// Whether a passage writes this word as a name. At the start of a sentence every word has a capital letter, so
/// one of the two places must be elsewhere.
fn is_proper(word: &str, name_in_answer: bool, sources: &[Source]) -> bool {
    sources
        .iter()
        .flat_map(|source| &source.sentences)
        .any(|sentence| {
            sentence.iter().flatten().enumerate().any(|(at, token)| {
            matches!(token, Token::Word { text, name, .. } if text == word && (*name || name_in_answer && at == 0))
        })
        })
}

/// Words of the subject: not common ones, and no values.
fn subject<'a>(tokens: impl IntoIterator<Item = &'a Token>) -> Vec<&'a str> {
    tokens
        .into_iter()
        .filter_map(|token| match token {
            Token::Word { text, .. } if !is_common(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Each statement with a value must be found in one passage, not put together from two.
fn in_one_place(asked: &Question, answer: &[Sentence], sources: &[Source]) -> Result<(), Reason> {
    if asked.difference || sources.len() < 2 {
        return Ok(());
    }
    let everywhere = |word: &str| sources.iter().any(|source| mentions(source.all(), word));
    for clause in answer.iter().flatten() {
        if !clause
            .iter()
            .any(|token| matches!(token, Token::Value { .. }))
        {
            continue;
        }
        let words: Vec<&str> = subject(clause)
            .into_iter()
            .filter(|word| everywhere(word))
            .collect();
        let whole = sources.iter().any(|source| {
            words.iter().all(|word| mentions(source.all(), word))
                && clause.iter().all(|token| match token {
                    Token::Value { amount, unit } => holds(source.all(), *amount, *unit),
                    Token::Word { .. } => true,
                })
        });
        if !whole {
            return Err(Reason::Mixed);
        }
    }
    Ok(())
}

/// All clauses of the sources in a row, and where each word was found, so that no word is looked up twice.
struct Index<'a> {
    clauses: Vec<&'a [Token]>,
    /// The clauses of each sentence.
    sentences: Vec<Range<usize>>,
    found: RefCell<HashMap<String, Rc<[bool]>>>,
}

impl<'a> Index<'a> {
    fn new(sources: &'a [Source]) -> Self {
        let mut clauses = Vec::new();
        let mut sentences = Vec::new();
        for sentence in sources.iter().flat_map(|source| &source.sentences) {
            let start = clauses.len();
            clauses.extend(sentence.iter().map(Vec::as_slice));
            sentences.push(start..clauses.len());
        }
        Self {
            clauses,
            sentences,
            found: RefCell::default(),
        }
    }

    /// For each clause, whether it mentions the word.
    fn having(&self, word: &str) -> Rc<[bool]> {
        let mut found = self.found.borrow_mut();
        if let Some(known) = found.get(word) {
            return Rc::clone(known);
        }
        let wanted = Wanted::new(word);
        let having: Rc<[bool]> = self
            .clauses
            .iter()
            .map(|clause| clause.iter().any(|token| wanted.is(token)))
            .collect();
        found.insert(word.to_owned(), Rc::clone(&having));
        having
    }

    fn tokens(&self, clauses: Range<usize>) -> impl Iterator<Item = &'a Token> {
        self.clauses[clauses].iter().copied().flatten()
    }
}

/// How much of a list of words some clauses mention. A word that few clauses have counts more, because it
/// tells more: in the terms of a guarantee, "motor" says more than "guarantee".
struct Weights(Vec<(Rc<[bool]>, usize)>);

impl Weights {
    fn new(words: &BTreeSet<&str>, index: &Index<'_>) -> Self {
        let weigh = |word: &&str| {
            let having = index.having(word);
            let count = having.iter().filter(|has| **has).count();
            (having, 1_000 / count.max(1))
        };
        Self(words.iter().map(weigh).collect())
    }

    fn of(&self, clauses: Range<usize>) -> usize {
        self.0
            .iter()
            .filter(|(having, _)| having[clauses.clone()].contains(&true))
            .map(|(_, weight)| weight)
            .sum()
    }
}

/// Looks for another value, or another sentence, that the question fits better.
fn best_fit(
    asked: &Question,
    answer: &[Sentence],
    sources: &[Source],
    index: &Index<'_>,
) -> Result<(), Reason> {
    if asked.difference {
        return Ok(());
    }
    let question: BTreeSet<&str> = subject(&asked.tokens).into_iter().collect();
    let (mut any, mut counted) = (false, false);
    for clause in answer.iter().flatten() {
        // Two questions in one, or two passages: only this statement's own words count.
        let mut words: BTreeSet<&str> = subject(clause).into_iter().collect();
        if sources.len() == 1 && asked.needs.len() < 2 {
            words.extend(&question);
        }
        let mut weights = None;
        for (at, token) in clause.iter().enumerate() {
            let Token::Value { amount, unit } = token else {
                continue;
            };
            label_fits(clause, at, sources)?;
            measure_fits(clause, at, sources)?;
            any = true;
            let weights = weights.get_or_insert_with(|| Weights::new(&words, index));
            counted |= value_fits(asked, *amount, *unit, weights, answer, index)?;
        }
    }
    if any && !counted && (asked.total || asked.needs.contains(&Need::Count)) {
        return Err(Reason::QuestionNotCovered);
    }
    sentence_fits(answer, &question, index)
}

/// The number in "space 4" or "class 6" tells one of several apart, so it must follow the same word.
fn label_fits(clause: &[Token], at: usize, sources: &[Source]) -> Result<(), Reason> {
    let label =
        |clause: &[Token], at: usize| match (at.checked_sub(1).map(|b| &clause[b]), &clause[at]) {
            (Some(Token::Word { text, .. }), Token::Value { amount, unit: None })
                if !is_common(text) =>
            {
                Some((stem(text), *amount))
            }
            _ => None,
        };
    let Some((word, amount)) = label(clause, at) else {
        return Ok(());
    };
    let mut known = sources
        .iter()
        .flat_map(|source| source.sentences.iter().flatten())
        .flat_map(|clause| (0..clause.len()).filter_map(|at| label(clause, at)))
        .filter(|(other, _)| *other == word)
        .peekable();
    if known.peek().is_some() && !known.any(|(_, other)| other == amount) {
        return Err(Reason::ValueNotInPassage);
    }
    Ok(())
}

/// "Four spoons of ghee, cardamom and cashew" does not say "four spoons of cashew": what is measured must stand with its
/// measure in the passage. This is held back only when the passage gives that measure to something else, and names the
/// thing in the same sentence.
fn measure_fits(clause: &[Token], at: usize, sources: &[Source]) -> Result<(), Reason> {
    let measured = |clause: &[Token], at: usize| {
        let Some(Token::Value { amount, unit: None }) = clause.get(at) else {
            return None;
        };
        let mut words = clause[at + 1..].iter().map_while(|token| match token {
            Token::Word { text, .. } => Some(text.as_str()),
            Token::Value { .. } => None,
        });
        let measure = words.next().filter(|word| !is_common(word))?;
        let thing = words.find(|word| !is_common(word))?;
        Some((*amount, stem(measure), thing.to_owned()))
    };
    let Some((amount, measure, thing)) = measured(clause, at) else {
        return Ok(());
    };
    let mut elsewhere = false;
    for sentence in sources.iter().flat_map(|source| &source.sentences) {
        for clause in sentence {
            let same = (0..clause.len())
                .filter_map(|at| measured(clause, at))
                .any(|(a, m, _)| a == amount && m == measure);
            if same {
                if mentions(clause, &thing) {
                    return Ok(());
                }
                elsewhere |= mentions(sentence.iter().flatten(), &thing);
            }
        }
    }
    if elsewhere {
        return Err(Reason::ValueNotInPassage);
    }
    Ok(())
}

fn value_fits(
    asked: &Question,
    amount: Amount,
    unit: Option<Unit>,
    words: &Weights,
    answer: &[Sentence],
    index: &Index<'_>,
) -> Result<bool, Reason> {
    let (mut own, mut other) = ((0, 0), (0, 0));
    // A bare number counts what it counts in the passage.
    let unit = unit.or_else(|| {
        index
            .tokens(0..index.clauses.len())
            .find_map(|token| match token {
                Token::Value { amount: a, unit } if *a == amount => *unit,
                _ => None,
            })
    });
    let mut counted = false;
    let mut replaced = None;
    for sentence in &index.sentences {
        for place in sentence.clone() {
            let clause = index.clauses[place];
            let score = LazyCell::new(|| (words.of(place..place + 1), words.of(sentence.clone())));
            for (at, token) in clause.iter().enumerate() {
                let Token::Value { amount: a, unit: u } = token else {
                    continue;
                };
                if holds([token], amount, unit) {
                    own = own.max(*score);
                    counted |=
                        asked.counted.as_deref().is_none_or(|noun| {
                            index.having(noun)[sentence.clone()].contains(&true)
                        }) && asked.unit.is_none_or(|wanted| *u == Some(wanted))
                            && (!asked.total || index.tokens(sentence.clone()).any(is_total));
                    let old = is_replaced(clause, at);
                    replaced = Some(replaced.unwrap_or(true) && old);
                } else if match (unit, u) {
                    (Some(unit), Some(u)) => unit.rivals(*u),
                    _ => false,
                } && *a != amount
                    && !holds(answer.iter().flatten().flatten(), *a, *u)
                {
                    other = other.max(*score);
                }
            }
        }
    }
    if replaced == Some(true) && !asked.earlier {
        return Err(Reason::AnotherFits);
    }
    if other > own {
        return Err(Reason::AnotherFits);
    }
    Ok(counted)
}

/// The first value in "from 24 to 26 pence" and "450 की जगह 500".
fn is_replaced(clause: &[Token], at: usize) -> bool {
    let word = |at: Option<usize>| match at.and_then(|at| clause.get(at)) {
        Some(Token::Word { text, .. }) => text.as_str(),
        _ => "",
    };
    let later = clause[at + 1..]
        .iter()
        .any(|token| matches!(token, Token::Value { .. }));
    let change = clause.iter().any(|token| {
        matches!(token, Token::Word { text, .. } if ["rises", "rise", "rose", "raised", "falls", "fell", "goes", "changes"].contains(&text.as_str()))
    });
    later
        && (change && word(at.checked_sub(1)) == "from" && word(Some(at + 1)) == "to"
            || word(Some(at + 1)) == "की" && word(Some(at + 2)) == "जगह"
            || word(Some(at + 1)) == "के" && word(Some(at + 2)) == "बजाय")
}

/// The sentence that the answer comes from should be one that the question is about.
fn sentence_fits(
    answer: &[Sentence],
    question: &BTreeSet<&str>,
    index: &Index<'_>,
) -> Result<(), Reason> {
    let tokens: Vec<&Token> = answer.iter().flatten().flatten().collect();
    let own = Weights::new(
        &subject(tokens.iter().copied()).into_iter().collect(),
        index,
    );
    let question = Weights::new(question, index);
    let fits = |sentence: &Range<usize>| {
        let values = tokens
            .iter()
            .filter(|token| match token {
                Token::Value { amount, unit } => {
                    holds(index.tokens(sentence.clone()), *amount, *unit)
                }
                Token::Word { .. } => false,
            })
            .count();
        (
            own.of(sentence.clone()) + values * 1_000,
            question.of(sentence.clone()),
        )
    };
    let all: Vec<(usize, usize)> = index.sentences.iter().map(fits).collect();
    let most = all.iter().map(|(from, _)| *from).max().unwrap_or(0);
    // The sentence after one about the subject mostly goes on about it.
    let about = |at: usize| {
        let before = at.checked_sub(1).map_or(0, |before| all[before].1);
        all[at].1.max(before)
    };
    let here = (0..all.len())
        .filter(|at| all[*at].0 == most)
        .map(about)
        .max()
        .unwrap_or(0);
    let best = all.iter().map(|(_, about)| *about).max().unwrap_or(0);
    if best >= 1_000 && here * 2 < best {
        return Err(Reason::AnotherFits);
    }
    Ok(())
}

/// The answer must not say yes where the passage says no.
fn same_direction(asked: &Question, answer: &[Sentence], index: &Index<'_>) -> Result<(), Reason> {
    let negated = |tokens: &[&Token]| {
        tokens
            .iter()
            .any(|token| matches!(token, Token::Word { text, .. } if NOT.contains(&text.as_str())))
    };
    let question_words: BTreeSet<&str> = subject(&asked.tokens).into_iter().collect();
    let question_negated = negated(&asked.tokens.iter().collect::<Vec<_>>());
    let single = answer.iter().flatten().count() == 1;
    for (sentence, clause) in answer
        .iter()
        .flat_map(|s| s.iter().map(move |clause| (s, clause)))
    {
        // "If the wind is strong" claims nothing.
        if matches!(clause.first(), Some(Token::Word { text, .. }) if ["if", "when", "अगर", "यदि", "जब"].contains(&text.as_str()))
        {
            continue;
        }
        let tokens: Vec<&Token> = clause.iter().collect();
        let own: BTreeSet<&str> = subject(tokens.iter().copied()).into_iter().collect();
        let mut words = own.clone();
        // "Chicken" answers "What should the dog not eat?", so it means "not chicken".
        let fragment = single && !asked.yes_no && own.is_disjoint(&question_words);
        if own.is_empty() && !asked.yes_no && !single {
            continue;
        }
        if own.is_empty() || asked.yes_no {
            words.extend(&question_words);
        }
        // "If cattle eat the crop, the insurance does not pay": the first half is not denied by itself.
        let elsewhere =
            !negated(&tokens) && negated(&sentence.iter().flatten().collect::<Vec<_>>());
        let said = negated(&tokens) || fragment && question_negated;
        let words = Weights::new(&words, index);
        let about = Weights::new(&question_words, index);
        let mut best = (0, 0);
        let mut found = Vec::new();
        for (place, clause) in index.clauses.iter().enumerate() {
            let score = (words.of(place..place + 1), about.of(place..place + 1));
            if score > best {
                best = score;
                found.clear();
            }
            if score == best && score.0 > 0 {
                found.push(negated(&clause.iter().collect::<Vec<_>>()));
            }
        }
        if !found.is_empty() && !elsewhere && !found.contains(&said) {
            return Err(Reason::Contradicts);
        }
    }
    Ok(())
}
