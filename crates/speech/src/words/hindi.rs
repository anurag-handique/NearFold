//! Hindi numbers. Each one below a hundred has a word of its own.

const BELOW_HUNDRED: [&str; 100] = [
    "शून्य",
    "एक",
    "दो",
    "तीन",
    "चार",
    "पाँच",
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
    "इक्कीस",
    "बाईस",
    "तेईस",
    "चौबीस",
    "पच्चीस",
    "छब्बीस",
    "सत्ताईस",
    "अट्ठाईस",
    "उनतीस",
    "तीस",
    "इकतीस",
    "बत्तीस",
    "तैंतीस",
    "चौंतीस",
    "पैंतीस",
    "छत्तीस",
    "सैंतीस",
    "अड़तीस",
    "उनतालीस",
    "चालीस",
    "इकतालीस",
    "बयालीस",
    "तैंतालीस",
    "चौवालीस",
    "पैंतालीस",
    "छियालीस",
    "सैंतालीस",
    "अड़तालीस",
    "उनचास",
    "पचास",
    "इक्यावन",
    "बावन",
    "तिरपन",
    "चौवन",
    "पचपन",
    "छप्पन",
    "सत्तावन",
    "अट्ठावन",
    "उनसठ",
    "साठ",
    "इकसठ",
    "बासठ",
    "तिरसठ",
    "चौंसठ",
    "पैंसठ",
    "छियासठ",
    "सड़सठ",
    "अड़सठ",
    "उनहत्तर",
    "सत्तर",
    "इकहत्तर",
    "बहत्तर",
    "तिहत्तर",
    "चौहत्तर",
    "पचहत्तर",
    "छिहत्तर",
    "सतहत्तर",
    "अठहत्तर",
    "उनासी",
    "अस्सी",
    "इक्यासी",
    "बयासी",
    "तिरासी",
    "चौरासी",
    "पचासी",
    "छियासी",
    "सत्तासी",
    "अट्ठासी",
    "नवासी",
    "नब्बे",
    "इक्यानवे",
    "बानवे",
    "तिरानवे",
    "चौरानवे",
    "पचानवे",
    "छियानवे",
    "सत्तानवे",
    "अट्ठानवे",
    "निन्यानवे",
];

pub fn cardinal(number: u64) -> String {
    if number < 100 {
        return BELOW_HUNDRED[number as usize].to_owned();
    }
    let (size, name) = match number {
        10_000_000.. => (10_000_000, "करोड़"),
        100_000.. => (100_000, "लाख"),
        1000.. => (1000, "हज़ार"),
        _ => (100, "सौ"),
    };
    let mut words = format!("{} {name}", cardinal(number / size));
    if !number.is_multiple_of(size) {
        words.push(' ');
        words.push_str(&cardinal(number % size));
    }
    words
}

/// 1999 is said as nineteen hundred ninety-nine, and 2025 like any number.
pub fn year(year: u64) -> String {
    if !(1100..2000).contains(&year) {
        return cardinal(year);
    }
    let mut words = format!("{} सौ", cardinal(year / 100));
    if !year.is_multiple_of(100) {
        words.push(' ');
        words.push_str(&cardinal(year % 100));
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn numbers_are_said_in_lakh_and_crore() {
        assert_eq!(cardinal(125_000), "एक लाख पच्चीस हज़ार");
        assert_eq!(cardinal(30_000_105), "तीन करोड़ एक सौ पाँच");
        assert_eq!(year(1900), "उन्नीस सौ");
        assert_eq!(BELOW_HUNDRED.iter().collect::<HashSet<_>>().len(), 100);
    }
}
