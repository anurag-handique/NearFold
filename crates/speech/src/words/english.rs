//! How English is pronounced, for a voice that reads sounds and not letters (Kokoro). Words come from its makers'
//! list. A word that is not in it, such as most names, is put together from known words, spelled, or sounded out
//! by rules. The signs are those of Misaki: `A I O W Y` are the vowels of day, eye, go, now and boy.

use super::Piece;
use std::collections::HashMap;

const BELOW_TWENTY: [&str; 20] = [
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
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

pub fn cardinal(number: u64) -> String {
    if number < 20 {
        return BELOW_TWENTY[number as usize].to_owned();
    }
    let (size, mut words) = match number {
        1_000_000_000.. => (1_000_000_000, cardinal(number / 1_000_000_000) + " billion"),
        1_000_000.. => (1_000_000, cardinal(number / 1_000_000) + " million"),
        1000.. => (1000, cardinal(number / 1000) + " thousand"),
        100.. => (100, cardinal(number / 100) + " hundred"),
        _ => (10, TENS[number as usize / 10].to_owned()),
    };
    if !number.is_multiple_of(size) {
        words.push(' ');
        words.push_str(&cardinal(number % size));
    }
    words
}

pub fn year(year: u64) -> String {
    let (first, last) = (year / 100, year % 100);
    match last {
        _ if first == 20 && last < 10 => cardinal(year),
        0 => cardinal(first) + " hundred",
        1..10 => format!("{} oh {}", cardinal(first), cardinal(last)),
        _ => format!("{} {}", cardinal(first), cardinal(last)),
    }
}

pub fn ordinal(number: u64) -> String {
    let words = cardinal(number);
    let (before, last) = words
        .rfind(' ')
        .map_or(("", words.as_str()), |at| words.split_at(at + 1));
    let last = match last {
        "one" => "first".to_owned(),
        "two" => "second".to_owned(),
        "three" => "third".to_owned(),
        "five" => "fifth".to_owned(),
        "eight" => "eighth".to_owned(),
        "nine" => "ninth".to_owned(),
        "twelve" => "twelfth".to_owned(),
        _ => match last.strip_suffix('y') {
            Some(start) => format!("{start}ieth"),
            None => format!("{last}th"),
        },
    };
    format!("{before}{last}")
}

/// The list gives the strong form, which sounds wrong inside a sentence.
const WEAK: [(&str, &str); 3] = [("a", "ɐ"), ("an", "ən"), ("to", "tə")];
/// What people say for these.
const SAID_AS: [(&str, &[&str]); 9] = [
    ("docx", &["doc", "x"]),
    ("xlsx", &["x", "l", "s", "x"]),
    ("pptx", &["p", "p", "t", "x"]),
    ("exe", &["e", "x", "e"]),
    ("gif", &["g", "i", "f"]),
    ("etc", &["et", "cetera"]),
    ("ok", &["o", "k"]),
    ("usa", &["u", "s", "a"]),
    ("ai", &["a", "i"]),
];

/// Its makers' list of words.
pub struct Pronouncer(HashMap<String, String>);

impl Pronouncer {
    /// A word and its sounds on each line, with spaces between them.
    pub fn new(list: &str) -> Self {
        let words = list.lines().filter_map(|line| {
            let (word, sounds) = line.split_once(' ')?;
            let sounds: String = sounds.split(' ').collect();
            (!sounds.is_empty()).then(|| (word.to_owned(), sounds))
        });
        Self(words.collect())
    }

    /// The sounds of one sentence.
    pub fn sounds(&self, pieces: &[Piece]) -> String {
        let mut all = String::new();
        for (at, piece) in pieces.iter().enumerate() {
            match piece {
                Piece::Mark(mark) => all.push(*mark),
                Piece::Word(word) => {
                    let sounds = if word.eq_ignore_ascii_case("the") {
                        let next = match pieces.get(at + 1) {
                            Some(Piece::Word(next)) => self.word(next),
                            _ => String::new(),
                        };
                        let before_vowel =
                            next.trim_start_matches(['ˈ', 'ˌ']).starts_with(is_vowel);
                        (if before_vowel { "ði" } else { "ðə" }).to_owned()
                    } else {
                        self.word(word)
                    };
                    if !sounds.is_empty() {
                        if !all.is_empty() {
                            all.push(' ');
                        }
                        all.push_str(&sounds);
                    }
                }
            }
        }
        all
    }

    fn word(&self, word: &str) -> String {
        let small: String = word.to_lowercase().chars().filter_map(plain).collect();
        if let Some((_, sounds)) = WEAK.iter().find(|(weak, _)| *weak == small) {
            return (*sounds).to_owned();
        }
        if let Some((_, parts)) = SAID_AS.iter().find(|(short, _)| *short == small) {
            return self.join(parts.iter().copied());
        }
        if let Some(sounds) = self.known(&small) {
            return sounds;
        }
        let letters: Vec<char> = small.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        // PDF, csv, HDFC.
        let is_short = letters.len() <= 5 && word.chars().all(|c| !c.is_lowercase());
        if is_short || !letters.iter().any(|c| "aeiouy".contains(*c)) {
            let letters: Vec<String> = letters.iter().take(12).map(char::to_string).collect();
            return self.join(letters.iter().map(String::as_str));
        }
        // NearFold, AnnualReport.
        if let Some(at) = hump(word) {
            return format!("{} {}", self.word(&word[..at]), self.word(&word[at..]));
        }
        // filename: two known words, the first as long as possible.
        if small.is_ascii() {
            for at in (3..small.len().saturating_sub(2)).rev() {
                let (first, second) = small.split_at(at);
                if let (Some(first), Some(second)) = (self.0.get(first), self.0.get(second)) {
                    return format!("{first}{}", second.replace('ˈ', "ˌ"));
                }
            }
        }
        sound_out(&letters)
    }

    /// From the list, also with an ending that it leaves out.
    fn known(&self, word: &str) -> Option<String> {
        if let Some(sounds) = self.0.get(word) {
            return Some(sounds.clone());
        }
        let base = |end: &str| {
            let base = word.strip_suffix(end).filter(|base| base.len() > 2)?;
            self.0.get(base).cloned()
        };
        let hissing = |end| base(end).filter(|base| base.ends_with(['s', 'z', 'ʃ', 'ʧ']));
        if let Some(sounds) = base("'s").or_else(|| base("s")).or_else(|| hissing("es")) {
            let end = match sounds.chars().next_back() {
                Some('s' | 'z' | 'ʃ' | 'ʒ' | 'ʧ' | 'ʤ') => "ᵻz",
                Some('p' | 't' | 'k' | 'f' | 'θ') => "s",
                _ => "z",
            };
            return Some(sounds + end);
        }
        let without_e = |end: &str| {
            let base = word.strip_suffix(end).filter(|base| base.len() > 2)?;
            self.0.get(&format!("{base}e")).cloned()
        };
        if let Some(sounds) = base("ing").or_else(|| without_e("ing")) {
            return Some(sounds + "ɪŋ");
        }
        if let Some(sounds) = base("ed").or_else(|| without_e("ed")) {
            let end = match sounds.chars().next_back() {
                Some('t' | 'd') => "ᵻd",
                Some('p' | 'k' | 'f' | 'θ' | 's' | 'ʃ' | 'ʧ') => "t",
                _ => "d",
            };
            return Some(sounds + end);
        }
        None
    }

    fn join<'a>(&self, words: impl Iterator<Item = &'a str>) -> String {
        let sounds: Vec<&str> = words
            .filter_map(|word| self.0.get(word).map(String::as_str))
            .collect();
        sounds.join(" ")
    }
}

/// Where a big letter follows a small one.
fn hump(word: &str) -> Option<usize> {
    let mut before = false;
    for (at, c) in word.char_indices() {
        if before && c.is_uppercase() {
            return Some(at);
        }
        before = c.is_lowercase();
    }
    None
}

/// Without accents, as far as names in Europe and India have them. Other scripts have no sounds here.
fn plain(c: char) -> Option<char> {
    Some(match c {
        'a'..='z' | '\'' => c,
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'æ' => 'a',
        'ç' | 'č' | 'ć' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
        'ñ' | 'ń' | 'ṇ' | 'ṅ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => 'u',
        'ś' | 'š' | 'ṣ' | 'ß' => 's',
        'ṭ' => 't',
        'ḍ' => 'd',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        'ł' => 'l',
        _ => return None,
    })
}

fn is_vowel(c: char) -> bool {
    "AIOWYaeiouɑɐæəɚɛɜɪɔʊʌᵻ".contains(c)
}

/// The longest first. Spellings of Indian names are in it, because English words are mostly in the list.
const SOUNDS: [(&str, &str); 50] = [
    ("tion", "ʃən"),
    ("sion", "ʒən"),
    ("igh", "I"),
    ("sch", "ʃ"),
    ("tch", "ʧ"),
    ("chh", "ʧ"),
    ("ksh", "kʃ"),
    ("sh", "ʃ"),
    ("ch", "ʧ"),
    ("th", "θ"),
    ("ph", "f"),
    ("ck", "k"),
    ("qu", "kw"),
    ("wh", "w"),
    ("gh", "ɡ"),
    ("kh", "k"),
    ("bh", "b"),
    ("dh", "d"),
    ("jh", "ʤ"),
    ("ng", "ŋ"),
    ("ee", "i"),
    ("ea", "i"),
    ("oo", "u"),
    ("ou", "W"),
    ("ow", "O"),
    ("ai", "A"),
    ("ay", "A"),
    ("ei", "A"),
    ("ey", "i"),
    ("oa", "O"),
    ("oi", "Y"),
    ("oy", "Y"),
    ("au", "ɔ"),
    ("aw", "ɔ"),
    ("aa", "ɑ"),
    ("ie", "i"),
    ("ar", "ɑɹ"),
    ("er", "əɹ"),
    ("ir", "ɪɹ"),
    ("or", "ɔɹ"),
    ("ur", "ɜɹ"),
    ("ce", "s"),
    ("ci", "sɪ"),
    ("cy", "si"),
    ("ue", "u"),
    ("eu", "ju"),
    ("zh", "ʒ"),
    ("gn", "ɡn"),
    ("x", "ks"),
    ("j", "ʤ"),
];

/// A guess at a word that no list has. Better a little wrong than left out.
fn sound_out(letters: &[char]) -> String {
    let consonant = |at: usize| letters.get(at).is_some_and(|c| !"aeiouy".contains(*c));
    let vowel = |at: usize| letters.get(at).is_some_and(|c| "aeiouy".contains(*c));
    let mut sounds = String::new();
    let mut same = [0; 4];
    let mut at = 0;
    while let Some(&c) = letters.get(at) {
        // A double letter is said once.
        if consonant(at) && at > 0 && letters[at - 1] == c {
            at += 1;
            continue;
        }
        let found = SOUNDS.iter().find(|(written, _)| {
            written.chars().enumerate().all(|(i, c)| letters.get(at + i) == Some(&c))
                // In "Anurag" the r belongs to the next part of the word.
                && !(written.len() == 2 && written.ends_with('r') && vowel(at + 2))
                && !(written.len() == 2 && written.starts_with('c') && vowel(at + 2) && !written.ends_with('h'))
        });
        if let Some((written, sound)) = found {
            sounds.push_str(sound);
            at += written.len();
            continue;
        }
        let last = at + 1 == letters.len();
        // "make": the last e is silent and makes the vowel before it long.
        let before_silent_e =
            consonant(at + 1) && letters.get(at + 2) == Some(&'e') && at + 3 == letters.len();
        let open = consonant(at + 1) && vowel(at + 2);
        sounds.push_str(match c {
            'a' if before_silent_e => "A",
            'a' if last => "ə",
            'a' if open && at > 0 => "ɑ",
            'a' => "æ",
            'e' if last && at > 1 => "",
            'e' => "ɛ",
            'i' if before_silent_e => "i",
            'i' if last => "i",
            'i' => "ɪ",
            'o' if before_silent_e || last || open => "O",
            'o' => "ɑ",
            'u' if before_silent_e || last || open => "u",
            'u' => "ʌ",
            'y' if at == 0 || vowel(at + 1) => "j",
            'y' if last => "i",
            'y' => "ɪ",
            'c' => "k",
            'g' => "ɡ",
            'r' => "ɹ",
            'q' => "k",
            _ => c.encode_utf8(&mut same),
        });
        at += 1;
    }
    // Said on its first part, like most English names.
    if let Some(at) = sounds.find(is_vowel) {
        sounds.insert(at, 'ˈ');
    }
    sounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::pieces;

    const LIST: &str = "i ˈ I\nfound f ˈ W n d\ntwo t ˈ u\nthe ð i\na A\nto t u\nnew n ˈ u\nnear n ˈ ɪ ɹ\nfold f ˈ O l d\n\
        folder f ˈ O l d ə ɹ\ndownload d ˈ W n l ˌ O d\napple ˈ æ p ə l\np p ˈ i\nd d ˈ i\nf ˈ ɛ f\ndot d ˈ ɑ t\nbox b ˈ ɑ k s\n\
        move m ˈ u v\nlist l ˈ ɪ s t\nbroken\n";

    fn say(text: &str) -> String {
        Pronouncer::new(LIST).sounds(&pieces(text, false))
    }

    #[test]
    fn no_word_is_left_out() {
        for (text, sounds) in [
            ("I found 2 folders.", "ˈI fˈWnd tˈu fˈOldəɹz."),
            ("the folder, the apple", "ðə fˈOldəɹ, ði ˈæpəl"),
            ("a new download to move", "ɐ nˈu dˈWnlˌOd tə mˈuv"),
            ("PDF a.pdf", "pˈi dˈi ˈɛf ɐ dˈɑt pˈi dˈi ˈɛf"),
            ("NearFold nearfold", "nˈɪɹ fˈOld nˈɪɹfˌOld"),
            ("boxes moved listed moving", "bˈɑksᵻz mˈuvd lˈɪstᵻd mˈuvɪŋ"),
            ("Anurag Darsana", "ˈænuɹæɡ dˈɑɹsɑnə"),
            ("Müller", "mˈʌləɹ"),
            ("फ़ाइल", ""),
        ] {
            assert_eq!(say(text), sounds, "{text}");
        }
    }

    #[test]
    fn numbers_are_said_as_people_say_them() {
        assert_eq!(cardinal(1_000_012), "one million twelve");
        assert_eq!(cardinal(342), "three hundred forty two");
        assert_eq!(year(1905), "nineteen oh five");
        assert_eq!(year(1900), "nineteen hundred");
        assert_eq!(ordinal(20), "twentieth");
        assert_eq!(ordinal(112), "one hundred twelfth");
    }
}
