//! Finds a file's name from words that were spoken, misspelt or only nearly right.
//!
//! The usual search wants each word as it stands in the name. That fails for "06 tables dot md", "oh six tables" or
//! "recepit". This is asked only when the usual search finds nothing. In order of trust:
//!
//! 1. **Clean-up**: spoken marks and numbers are written as people type them.
//! 2. **Squashing**: both sides without spaces, marks and capitals, so "06 tables dot md" is "06tables.md".
//! 3. **Splitting**: `HousePlan_06` has the words house, plan and 06, which can be asked for in any order.
//! 4. **Spelling**: one or two wrong, missing or swapped letters in a longer word.
//! 5. **Sound**: words that sound the same in English, such as "recete" and "receipt".
//!
//! Digits never match by likeness: 2025 is not nearly 2026.

/// Spoken marks between the parts of a name.
const MARKS: &[(&str, &str)] = &[
    ("dot", "."),
    ("underscore", "_"),
    ("dash", "-"),
    ("hyphen", "-"),
];

/// Words that are not the beginning of a name, so that a dot after them begins it.
const BEFORE_NAME: &[&str] = &[
    "the", "this", "that", "my", "all", "move", "put", "rename", "find", "open", "show", "named",
    "called", "from", "to", "into",
];

/// What people say after "dot" for a type of file.
const TYPES: &[(&str, &str)] = &[
    ("markdown", "md"),
    ("text", "txt"),
    ("jpeg", "jpg"),
    ("excel", "xlsx"),
    ("word", "docx"),
    ("powerpoint", "pptx"),
];

const ONES: &[&str] = &[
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
];
const TENS: &[&str] = &[
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The best score: every letter and digit agrees.
const SAME: u32 = 1000;
/// A wrong letter or two in the whole name.
const NEARLY: u32 = 750;
/// Every word was found somewhere in the name.
const WORDS: u32 = 700;
/// Names are short. This bounds the work for a hostile one.
const MOST: usize = 120;

/// Writes spoken marks the way they are typed: "06 tables dot m d" becomes "06 tables.md". Ordinary sentences stay as
/// they are, so this is safe for any request.
#[must_use]
pub fn typed(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain: Vec<String> = words.iter().map(|word| bare(word)).collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < words.len() {
        let mark = MARKS
            .iter()
            .find(|(said, _)| *said == plain[at])
            .map(|(_, mark)| *mark);
        if let Some(mark) = mark.filter(|_| !kept.is_empty() && at + 1 < words.len()) {
            // "Move the dot env" has a name that begins with its dot.
            if mark == "." && BEFORE_NAME.contains(&plain[at - 1].as_str()) {
                kept.push(' ');
            }
            kept.push_str(mark);
            at += 1;
            // Single letters after it belong together: "dot p d f".
            let letters = plain[at..]
                .iter()
                .take_while(|word| word.chars().count() == 1)
                .count();
            if letters > 1 {
                kept.push_str(&plain[at..at + letters].concat());
                at += letters;
            } else {
                let word = plain[at].as_str();
                let known = TYPES.iter().find(|(said, _)| mark == "." && *said == word);
                kept.push_str(known.map_or(words[at], |(_, end)| end));
                at += 1;
            }
            continue;
        }
        if !kept.is_empty() {
            kept.push(' ');
        }
        // "Oh six" is a number only together.
        if at + 1 < words.len()
            && matches!(plain[at].as_str(), "oh" | "o" | "zero")
            && let Some(digit) = digit(&plain[at + 1])
        {
            kept.push('0');
            kept.push_str(&digit);
            at += 2;
            continue;
        }
        kept.push_str(words[at]);
        at += 1;
    }
    kept
}

/// Words about files that the speech models split or write in another way.
#[must_use]
pub fn file_words(text: &str) -> String {
    const HEARD: &[(&[&str], &str)] = &[
        (&["neo", "file"], "Neofile"),
        (&["neo", "files"], "Neofile"),
        (&["in", "voice"], "invoice"),
        (&["in", "voices"], "invoices"),
        (&["pay", "slip"], "payslip"),
        (&["pay", "slips"], "payslips"),
        (&["spread", "sheet"], "spreadsheet"),
        (&["p", "d", "f"], "PDF"),
        (&["p.d.f"], "PDF"),
        (&["pdf"], "PDF"),
    ];
    let words: Vec<&str> = text.split(' ').collect();
    let plain = |word: &str| {
        word.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let mut kept: Vec<String> = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let found = HEARD.iter().find(|(said, _)| {
            words
                .get(at..at + said.len())
                .is_some_and(|here| here.iter().zip(*said).all(|(a, b)| plain(a) == *b))
        });
        let Some((said, meant)) = found else {
            kept.push(words[at].to_owned());
            at += 1;
            continue;
        };
        at += said.len();
        // The mark at the end of the sentence stays.
        let last = words[at - 1];
        let end = last.trim_end_matches(|c: char| !c.is_alphanumeric()).len();
        kept.push(format!("{meant}{}", &last[end..]));
    }
    kept.join(" ")
}

/// What somebody is looking for, made ready to be compared with many names.
pub struct Wanted {
    /// As it was given, and with numbers in digits if that is different.
    ways: Vec<Way>,
}

struct Way {
    squashed: Vec<char>,
    words: Vec<Word>,
}

struct Word {
    text: Vec<char>,
    number: bool,
    sound: String,
}

impl Wanted {
    /// `None` if there is too little to look for.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let text = typed(text);
        let mut ways = Vec::new();
        for text in [digits(&text), text] {
            let way = Way::new(&text);
            if way.squashed.len() >= 2
                && !ways
                    .iter()
                    .any(|other: &Way| other.squashed == way.squashed)
            {
                ways.push(way);
            }
        }
        (!ways.is_empty()).then_some(Self { ways })
    }

    /// How well a name fits, up to 1000, or `None` if it does not.
    #[must_use]
    pub fn score(&self, name: &str) -> Option<u32> {
        let name = &name[..name.floor_char_boundary(MOST * 2)];
        let whole = squash(name);
        let stem = name
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or_else(|| whole.clone(), |(stem, _)| squash(stem));
        let words = split(name);
        self.ways
            .iter()
            .filter_map(|way| way.score(&whole, &stem, &words))
            .max()
    }
}

/// A word of a question that no document has, perhaps misspelt or misheard.
pub struct Misspelt(Word);

impl Misspelt {
    /// `None` for short words and numbers, where a likeness says nothing.
    #[must_use]
    pub fn new(word: &str) -> Option<Self> {
        let text = squash(word);
        (text.len() >= 4 && !text.iter().any(char::is_ascii_digit)).then(|| {
            Self(Word {
                number: false,
                sound: sound(&text),
                text,
            })
        })
    }

    /// How likely it is that this word was meant, or `None`.
    #[must_use]
    pub fn score(&self, word: &str) -> Option<u32> {
        // Most words differ in length already, so they are not looked at.
        if word.len() > MOST || word.chars().count().abs_diff(self.0.text.len()) > 3 {
            return None;
        }
        self.0.fits(&squash(word))
    }
}

impl Way {
    fn new(text: &str) -> Self {
        Self {
            squashed: squash(text),
            words: split(text)
                .into_iter()
                .map(|text| Word {
                    number: text.iter().all(char::is_ascii_digit),
                    sound: sound(&text),
                    text,
                })
                .collect(),
        }
    }

    fn score(&self, whole: &[char], stem: &[char], words: &[Vec<char>]) -> Option<u32> {
        let wanted = self.squashed.as_slice();
        if wanted == whole {
            return Some(SAME);
        }
        if wanted == stem {
            return Some(SAME - 50);
        }
        let least = wanted.len() >= 3;
        if least && whole.starts_with(wanted) {
            return Some(SAME - 100);
        }
        if least && whole.windows(wanted.len()).any(|part| part == wanted) {
            return Some(SAME - 150);
        }
        let by_words = self.by_words(words);
        // A slip that runs over the end of a word, such as "house hold" for "houshold".
        let allowed = (wanted.len() / 5).min(3);
        let same_digits = |other: &[char]| {
            let digits = |text: &[char]| -> Vec<char> {
                text.iter()
                    .filter(|c| c.is_ascii_digit())
                    .copied()
                    .collect()
            };
            digits(wanted) == digits(other)
        };
        let nearly = [whole, stem]
            .into_iter()
            .filter(|other| allowed > 0 && same_digits(other))
            .filter_map(|other| distance(wanted, other, allowed))
            .min()
            .map(|slips| NEARLY - 40 * slips as u32);
        by_words.max(nearly)
    }

    fn by_words(&self, name: &[Vec<char>]) -> Option<u32> {
        let mut sum = 0;
        for word in &self.words {
            sum += name.iter().filter_map(|other| word.fits(other)).max()?;
        }
        let count = self.words.len() as u32;
        // Of two names with all the words, the shorter one says less besides.
        let besides = (name.len() as u32).saturating_sub(count).min(10) * 5;
        (count > 0).then(|| WORDS * (sum / count) / 100 - besides)
    }
}

impl Word {
    /// From 0 to 100.
    fn fits(&self, other: &[char]) -> Option<u32> {
        if self.text == other {
            return Some(100);
        }
        if self.number || other.iter().all(char::is_ascii_digit) {
            let plain = |text: &[char]| -> String {
                let text: String = text.iter().collect();
                text.trim_start_matches('0').to_owned()
            };
            let both = self.number && other.iter().all(char::is_ascii_digit);
            return (both && plain(&self.text) == plain(other)).then_some(95);
        }
        if self.text.len() >= 3 && other.starts_with(&self.text) {
            return Some(90);
        }
        // "Invoices" for "invoice".
        if other.len() >= 4 && self.text.starts_with(other) && self.text.len() - other.len() <= 2 {
            return Some(85);
        }
        let allowed = match self.text.len() {
            0..=3 => 0,
            4..=7 => 1,
            _ => 2,
        };
        if allowed > 0
            && let Some(slips) = distance(&self.text, other, allowed)
        {
            return Some(85 - 10 * slips as u32);
        }
        (self.text.len() >= 4
            && other.len() >= 4
            && self.sound.len() >= 2
            && self.text[0] == other[0]
            && self.sound == sound(other))
        .then_some(60)
    }
}

/// In small letters, without marks at its ends.
fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// One letter without its accent, for the letters that European languages use most.
fn plain(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        letter => letter,
    }
}

/// A name or what was typed in small letters without accents, and with single spaces for the marks between its words.
/// Its words also part where small letters turn to capitals. The dot before the type stays.
#[must_use]
pub fn plain_name(text: &str) -> String {
    let mut name = String::with_capacity(text.len() + 4);
    let last_dot = text.rfind('.');
    let mut before = ' ';
    for (at, letter) in text.char_indices() {
        let dot = letter == '.' && at > 0 && Some(at) == last_dot;
        let gap = matches!(letter, ' ' | '_' | '-' | '.' | '\u{a0}') && !dot;
        let parts = gap || before.is_lowercase() && letter.is_uppercase();
        if parts && !name.is_empty() && !name.ends_with(' ') {
            name.push(' ');
        }
        // An accent can also be a sign of its own.
        if !gap && !matches!(letter, '\u{300}'..='\u{36f}') {
            name.extend(letter.to_lowercase().map(plain));
        }
        before = letter;
    }
    name
}

/// A sign that sits on a letter in Hindi is part of its word.
fn in_word(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '\u{900}'..='\u{963}')
}

fn squash(text: &str) -> Vec<char> {
    text.chars()
        .filter(|&letter| in_word(letter))
        .flat_map(char::to_lowercase)
        .map(plain)
        .take(MOST)
        .collect()
}

/// The words of a name: also where small letters turn to capitals, and letters to digits.
fn split(text: &str) -> Vec<Vec<char>> {
    let mut words: Vec<Vec<char>> = Vec::new();
    let mut before: Option<char> = None;
    for letter in text.chars().take(MOST) {
        if !in_word(letter) {
            before = None;
            continue;
        }
        let begins = before.is_none_or(|before| {
            (before.is_lowercase() && letter.is_uppercase())
                || before.is_ascii_digit() != letter.is_ascii_digit()
        });
        if begins {
            words.push(Vec::new());
        }
        if let Some(word) = words.last_mut() {
            word.extend(letter.to_lowercase().map(plain));
        }
        before = Some(letter);
    }
    words
}

fn digit(word: &str) -> Option<String> {
    let value = ONES.iter().take(10).position(|one| *one == word);
    value.map(|value| value.to_string()).or_else(|| {
        (word.len() == 1 && word.bytes().all(|byte| byte.is_ascii_digit())).then(|| word.to_owned())
    })
}

/// Numbers in words become digits, side by side as years are said: "twenty twenty six" is 2026.
fn digits(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut kept: Vec<String> = Vec::new();
    let mut number = String::new();
    let mut at = 0;
    while at < words.len() {
        let word = bare(words[at]);
        let next = words.get(at + 1).map(|word| bare(word));
        let one = ONES.iter().position(|one| *one == word);
        let ten = TENS.iter().position(|ten| *ten == word);
        let after = next
            .as_deref()
            .and_then(|next| ONES.iter().position(|one| *one == next));
        match (one, ten) {
            (Some(one), _) if next.as_deref() == Some("thousand") => {
                at += 1;
                let mut value = one * 1000;
                // "Two thousand and twenty six".
                let rest =
                    at + 1 + usize::from(words.get(at + 1).is_some_and(|word| *word == "and"));
                let word_at = |at: usize| words.get(at).map(|word| bare(word)).unwrap_or_default();
                let small = |word: &str| ONES.iter().position(|one| *one == word);
                if let Some(ten) = TENS.iter().position(|ten| *ten == word_at(rest)) {
                    value += (ten + 2) * 10;
                    at = rest;
                    if let Some(one) = small(&word_at(rest + 1)).filter(|one| (1..10).contains(one))
                    {
                        value += one;
                        at += 1;
                    }
                } else if let Some(one) = small(&word_at(rest)) {
                    value += one;
                    at = rest;
                }
                number.push_str(&value.to_string());
            }
            (Some(one), _) => number.push_str(&one.to_string()),
            (_, Some(ten)) => {
                let one = after.filter(|one| (1..10).contains(one));
                at += usize::from(one.is_some());
                number.push_str(&((ten + 2) * 10 + one.unwrap_or(0)).to_string());
            }
            _ => {
                if !number.is_empty() {
                    kept.push(std::mem::take(&mut number));
                }
                kept.push(words[at].to_owned());
            }
        }
        at += 1;
    }
    if !number.is_empty() {
        kept.push(number);
    }
    kept.join(" ")
}

/// How many letters are wrong, missing, too many or swapped with the next one, if at most `most`.
fn distance(a: &[char], b: &[char], most: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let change = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j - 1] + change).min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        if row.iter().min().is_none_or(|least| *least > most) {
            return None;
        }
        before = std::mem::replace(&mut last, row);
    }
    last.last().copied().filter(|slips| *slips <= most)
}

/// A short code that is the same for English words that sound alike. Empty for other writing.
fn sound(word: &[char]) -> String {
    if !word.iter().all(char::is_ascii_lowercase) {
        return String::new();
    }
    let text: String = word.iter().collect();
    let text = [
        ("eipt", "et"),
        ("tch", "c"),
        ("ght", "t"),
        ("dge", "j"),
        ("ph", "f"),
        ("ck", "k"),
        ("sch", "sk"),
        ("sh", "x"),
        ("ch", "x"),
        ("kn", "n"),
        ("wr", "r"),
        ("qu", "kw"),
        ("ce", "se"),
        ("ci", "si"),
        ("cy", "sy"),
        ("c", "k"),
        ("z", "s"),
        ("q", "k"),
    ]
    .iter()
    .fold(text, |text, (from, to)| text.replace(from, to));
    let mut code = String::new();
    for (at, letter) in text.chars().enumerate() {
        let silent = matches!(letter, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'h' | 'w');
        if (at == 0 || !silent) && !code.ends_with(letter) {
            code.push(letter);
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &[&str] = &[
        "06tables.md",
        "07tables.md",
        "Receipt_Boiler_2025.pdf",
        "Receipt_Boiler_2026.pdf",
        "HousePlan-final.docx",
        "Invoice-0412-Harbour-Print.pdf",
        "photo.jpg",
        "किराया अनुबंध.pdf",
    ];

    fn best(text: &str) -> Option<&'static str> {
        let wanted = Wanted::new(text)?;
        NAMES
            .iter()
            .filter_map(|name| Some((wanted.score(name)?, *name)))
            .max_by_key(|(score, _)| *score)
            .map(|(_, name)| name)
    }

    #[test]
    fn a_spoken_name_is_found() {
        for said in [
            "06 tables dot md",
            "06 tables dot M D",
            "oh six tables dot markdown",
            "zero six tables",
            "six tables",
            "06 Tables .md",
            "06tables",
        ] {
            assert_eq!(best(said), Some("06tables.md"), "{said}");
        }
        assert_eq!(
            best("boiler receipt twenty twenty six"),
            Some("Receipt_Boiler_2026.pdf")
        );
        assert_eq!(
            best("receipt boiler two thousand and twenty five"),
            Some("Receipt_Boiler_2025.pdf")
        );
        assert_eq!(best("house plan"), Some("HousePlan-final.docx"));
        assert_eq!(best("किराया"), Some("किराया अनुबंध.pdf"));
    }

    #[test]
    fn slips_and_sounds_are_forgiven() {
        for said in [
            "harbor print invoice",
            "invoise harbour",
            "Inovice 0412",
            "invoices harbour",
        ] {
            assert_eq!(best(said), Some("Invoice-0412-Harbour-Print.pdf"), "{said}");
        }
        assert_eq!(best("foto"), None);
        assert!(best("recete boiler").is_some_and(|name| name.starts_with("Receipt")));
    }

    #[test]
    fn a_misspelt_word_is_recognised() {
        let score = |word, meant| Misspelt::new(word).and_then(|word| word.score(meant));
        assert!(score("recepit", "receipt") > score("recepit", "recipe"));
        assert!(score("recete", "receipt").is_some());
        assert!(score("insurence", "insurance").is_some());
        assert_eq!(score("insurance", "invoice"), None);
        assert!(Misspelt::new("2026").is_none() && Misspelt::new("rnt").is_none());
    }

    #[test]
    fn what_is_different_is_not_found() {
        for said in [
            "08 tables",
            "receipt boiler 2024",
            "holiday",
            "tables of contents",
            "a",
            "",
            ".",
        ] {
            assert_eq!(best(said), None, "{said}");
        }
    }

    #[test]
    fn requests_are_written_as_typed() {
        assert_eq!(typed("find 06 tables dot md"), "find 06 tables.md");
        assert_eq!(typed("open report dot p d f"), "open report.pdf");
        assert_eq!(typed("my underscore file dash two"), "my_file-two");
        assert_eq!(typed("oh six tables"), "06 tables");
        for same in ["dot", "find one direction", "oh no", "What is due?", ""] {
            assert_eq!(typed(same), same);
        }
    }

    #[test]
    fn words_about_files_are_written_as_people_write_them() {
        assert_eq!(file_words("find my in voice."), "find my invoice.");
        assert_eq!(file_words("Open the P D F?"), "Open the PDF?");
        assert_eq!(file_words("What can neo file do"), "What can Neofile do");
        assert_eq!(
            file_words("the new file in my folder"),
            "the new file in my folder"
        );
        assert_eq!(file_words(""), "");
    }

    #[test]
    fn long_and_odd_names_are_safe() {
        let wanted = Wanted::new(&"a b ".repeat(200)).unwrap();
        assert_eq!(wanted.score(&"é".repeat(5000)), None);
        for name in ["", ".", "....", ".gitignore", "\u{301}", "🙂.png"] {
            let _ = wanted.score(name);
        }
    }
}
