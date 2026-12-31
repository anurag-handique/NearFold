//! The word lists. Words are compared without differences in capitals and in Hindi spelling.

use crate::Currency;
use std::collections::HashMap;
use std::sync::LazyLock;

/// What a word means in a date or an amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sense {
    None,
    /// `short` for "Aug" and "अग.".
    Month {
        month: u8,
        short: bool,
    },
    /// st, nd, rd, th.
    Ordinal,
    /// AM and PM, after the hour.
    Clock,
    /// Another calendar: the year beside it is not an ordinary one.
    Era,
    /// "सन्" before a year.
    YearWord,
    /// "day" in "15th day of August".
    DayWord,
    /// "Date" and its short forms.
    DateWord,
    /// Before a number that looks like a short date: "version 4.10.12", "No. 5-9-22".
    NumberMark,
    /// 0 to 19 in English, 0 to 99 in Hindi.
    Small(u8),
    /// 20, 30 to 90 in English. One of 1 to 9 can follow.
    Tens(u8),
    /// 1.5 and 2.5: डेढ़, ढाई. Held in tenths.
    Fraction(u8),
    /// Added to the number that follows, in hundredths: साढ़े, सवा, पौने.
    Shift(i8),
    /// hundred, thousand, lakh: the number of zeros.
    Times(u8),
    /// K, M, B: only directly after the digits. The number of zeros.
    Letter(u8),
    /// L: lakh, or an initial or litres.
    Lakh,
    /// Cr: crore, or credit on a bank statement.
    Cr,
    /// ₹, Rs, INR. Mostly before the number.
    Mark(Currency),
    /// rupees, रुपये. Mostly after the number.
    Money(Currency),
    Paise,
    And,
    /// Between the two ends of a range.
    To,
    Of,
    The,
}

/// What a word means in the name of an organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    None,
    /// Private, Pvt.
    LegalStart,
    /// Limited, Ltd, LLP.
    LegalEnd,
    /// Bank, University.
    Kind,
    /// Ministry, Department: the name after "of" can hold "and".
    Office,
    /// "Company" and "Firm" are kinds, and labels before a colon.
    KindOrLabel,
    /// "Vendor:"
    Label,
    /// "Sold by:"
    Sold,
    By,
    /// "Name" in "Company name:".
    Name,
    /// "मेसर्स"
    Firm,
    /// Written with a capital at the start of a sentence, line or label, but not part of a name.
    Lead,
    /// Says something about a kind and is no name alone: "Savings Bank", "Public School".
    General,
    /// Ends the part after "of", and turns "Limited" into an ordinary word.
    After,
    /// Hindi words that are not part of a name.
    Stop,
}

pub(crate) const LAKH: i128 = 100_000;
pub(crate) const CRORE: i128 = 10_000_000;

const LONGEST: usize = 64;

static SENSES: LazyLock<HashMap<String, Sense>> = LazyLock::new(|| senses().collect());
static ROLES: LazyLock<HashMap<String, Role>> = LazyLock::new(|| roles().collect());

/// Both meanings of a word. `room` is used again for each word.
pub(crate) fn look_up(word: &str, room: &mut String) -> (Sense, Role) {
    if word.len() > LONGEST {
        return (Sense::None, Role::None);
    }
    plain(word, room);
    (
        SENSES.get(room.as_str()).copied().unwrap_or(Sense::None),
        ROLES.get(room.as_str()).copied().unwrap_or(Role::None),
    )
}

/// The same word in one spelling: small letters, no nukta, and every nasal sign as an anusvara, so that
/// फ़रवरी and फरवरी, पाँच and पांच, सितम्बर and सितंबर are the same.
fn plain(word: &str, room: &mut String) {
    room.clear();
    let mut letters = word.chars().peekable();
    while let Some(letter) = letters.next() {
        let letter = match letter {
            '\u{93c}' | '\u{200c}' | '\u{200d}' => continue,
            '\u{901}' => '\u{902}',
            '\u{958}' => 'क',
            '\u{959}' => 'ख',
            '\u{95a}' => 'ग',
            '\u{95b}' => 'ज',
            '\u{95c}' => 'ड',
            '\u{95d}' => 'ढ',
            '\u{95e}' => 'फ',
            '\u{95f}' => 'य',
            'ङ' | 'ञ' | 'ण' | 'न' | 'म' if letters.peek() == Some(&'\u{94d}') => {
                let mut ahead = letters.clone();
                ahead.next();
                // The letters क to भ without the nasal ones are the stops.
                let stop = ahead.peek().is_some_and(|next| {
                    ('क'..='भ').contains(next) && !matches!(next, 'ङ' | 'ञ' | 'ण' | 'न' | '\u{929}')
                });
                if stop {
                    letters.next();
                    '\u{902}'
                } else {
                    letter
                }
            }
            other => other,
        };
        room.extend(letter.to_lowercase());
    }
}

fn entries<T: Copy>(list: &'static [(&'static str, T)]) -> impl Iterator<Item = (String, T)> {
    list.iter().flat_map(|&(words, meaning)| {
        words.split(' ').map(move |word| {
            let mut key = String::new();
            plain(word, &mut key);
            (key, meaning)
        })
    })
}

fn senses() -> impl Iterator<Item = (String, Sense)> {
    let months = MONTHS.iter().zip(1..).flat_map(|(&(full, short), month)| {
        [(full, false), (short, true)]
            .into_iter()
            .flat_map(move |(words, short)| {
                words
                    .split(' ')
                    .map(move |word| (word, Sense::Month { month, short }))
            })
    });
    let hindi = HINDI_NUMBERS.iter().zip(1..).flat_map(|(&words, number)| {
        words
            .split(' ')
            .map(move |word| (word, Sense::Small(number)))
    });
    let english = ENGLISH_NUMBERS
        .split(' ')
        .zip(0..)
        .map(|(word, number)| (word, Sense::Small(number)));
    months
        .chain(hindi)
        .chain(english)
        .map(|(word, sense)| {
            let mut key = String::new();
            plain(word, &mut key);
            (key, sense)
        })
        .chain(entries(SENSE_WORDS))
}

fn roles() -> impl Iterator<Item = (String, Role)> {
    entries(ROLE_WORDS)
}

const MONTHS: [(&str, &str); 12] = [
    ("january जनवरी", "jan जन"),
    ("february फरवरी", "feb फर"),
    ("march मार्च", "mar"),
    ("april अप्रैल", "apr अप्रै"),
    ("may मई", ""),
    ("june जून", "jun"),
    ("july जुलाई", "jul जुल"),
    ("august अगस्त", "aug अग"),
    ("september सितंबर", "sep sept सित"),
    ("october अक्टूबर अक्तूबर", "oct अक्टू अक्तू"),
    ("november नवंबर", "nov नव"),
    ("december दिसंबर", "dec दिस"),
];

const ENGLISH_NUMBERS: &str = "zero one two three four five six seven eight nine ten eleven twelve \
    thirteen fourteen fifteen sixteen seventeen eighteen nineteen";

/// 1 to 99. Hindi has its own word for each.
const HINDI_NUMBERS: [&str; 99] = [
    "एक",
    "दो",
    "तीन",
    "चार",
    "पाँच",
    "छह छः छ",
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
    "अठारह अट्ठारह",
    "उन्नीस",
    "बीस",
    "इक्कीस",
    "बाईस बाइस",
    "तेईस तेइस",
    "चौबीस",
    "पच्चीस",
    "छब्बीस",
    "सत्ताईस सत्ताइस",
    "अट्ठाईस अट्ठाइस अठाईस अठाइस",
    "उनतीस उन्तीस",
    "तीस",
    "इकतीस इकत्तीस",
    "बत्तीस",
    "तैंतीस तेंतीस",
    "चौंतीस",
    "पैंतीस",
    "छत्तीस",
    "सैंतीस",
    "अड़तीस",
    "उनतालीस उन्तालीस",
    "चालीस",
    "इकतालीस",
    "बयालीस बियालीस",
    "तैंतालीस तेंतालीस",
    "चौवालीस चवालीस चौंवालीस",
    "पैंतालीस",
    "छियालीस",
    "सैंतालीस",
    "अड़तालीस",
    "उनचास उन्चास",
    "पचास",
    "इक्यावन",
    "बावन",
    "तिरपन तिरेपन",
    "चौवन",
    "पचपन",
    "छप्पन",
    "सत्तावन",
    "अट्ठावन अठावन",
    "उनसठ",
    "साठ",
    "इकसठ",
    "बासठ",
    "तिरसठ तिरेसठ",
    "चौंसठ चौसठ",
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
    "उनासी उन्यासी",
    "अस्सी",
    "इक्यासी",
    "बयासी",
    "तिरासी",
    "चौरासी",
    "पचासी",
    "छियासी",
    "सत्तासी सतासी",
    "अट्ठासी अठासी",
    "नवासी",
    "नब्बे",
    "इक्यानवे इक्यानबे",
    "बानवे बानबे",
    "तिरानवे तिरानबे",
    "चौरानवे चौरानबे",
    "पचानवे पचानबे पंचानवे पंचानबे",
    "छियानवे छियानबे",
    "सत्तानवे सत्तानबे",
    "अट्ठानवे अट्ठानबे अठानवे अठानबे",
    "निन्यानवे निन्यानबे",
];

const SENSE_WORDS: &[(&str, Sense)] = &[
    ("st nd rd th वीं वां", Sense::Ordinal),
    ("am pm hrs बजे", Sense::Clock),
    (
        "saka shaka samvat शक संवत संवत् सम्वत सम्वत् विक्रमी हिजरी hijri",
        Sense::Era,
    ),
    ("सन सन्", Sense::YearWord),
    ("day", Sense::DayWord),
    (
        "date dated dt dob doj on दिनांक दिनाँक तारीख तिथि दि",
        Sense::DateWord,
    ),
    (
        "v ver version section sec clause rule para article chapter figure fig table no nos number \
         धारा नियम संस्करण अध्याय नं संख्या सं क्रमांक",
        Sense::NumberMark,
    ),
    ("twenty", Sense::Tens(20)),
    ("thirty", Sense::Tens(30)),
    ("forty fourty", Sense::Tens(40)),
    ("fifty", Sense::Tens(50)),
    ("sixty", Sense::Tens(60)),
    ("seventy", Sense::Tens(70)),
    ("eighty", Sense::Tens(80)),
    ("ninety", Sense::Tens(90)),
    ("डेढ़", Sense::Fraction(15)),
    ("ढाई अढ़ाई", Sense::Fraction(25)),
    ("साढ़े", Sense::Shift(50)),
    ("सवा", Sense::Shift(25)),
    ("पौने", Sense::Shift(-25)),
    ("hundred सौ", Sense::Times(2)),
    ("thousand hazar hajar हज़ार", Sense::Times(3)),
    ("lakh lakhs lac lacs लाख", Sense::Times(5)),
    ("million mn mln", Sense::Times(6)),
    ("crore crores crs karod करोड़", Sense::Times(7)),
    ("billion bn अरब", Sense::Times(9)),
    ("खरब", Sense::Times(11)),
    ("trillion tn", Sense::Times(12)),
    ("k", Sense::Letter(3)),
    ("m", Sense::Letter(6)),
    ("b", Sense::Letter(9)),
    ("l", Sense::Lakh),
    ("cr", Sense::Cr),
    ("rs inr रु रू", Sense::Mark(Currency::Rupee)),
    (
        "rupee rupees रुपये रुपए रुपया रुपयों रुपयो रुपयें रूपये रूपए रूपया रूपयों रुपय",
        Sense::Money(Currency::Rupee),
    ),
    ("usd", Sense::Mark(Currency::Dollar)),
    ("dollar dollars डॉलर", Sense::Money(Currency::Dollar)),
    ("eur", Sense::Mark(Currency::Euro)),
    ("euro euros यूरो", Sense::Money(Currency::Euro)),
    // "pounds" and "पाउंड" are weights too.
    ("gbp", Sense::Mark(Currency::Pound)),
    ("paise paisa पैसे पैसा", Sense::Paise),
    ("and और व एवं तथा", Sense::And),
    ("to से", Sense::To),
    ("of", Sense::Of),
    ("the", Sense::The),
];

const ROLE_WORDS: &[(&str, Role)] = &[
    ("private pvt प्राइवेट प्रा", Role::LegalStart),
    (
        "limited ltd llp llc inc incorporated plc gmbh लिमिटेड लि एलएलपी",
        Role::LegalEnd,
    ),
    (
        "bank university college school hospital institute trust foundation society association \
         corporation corp council committee commission board authority court union federation \
         co sons brothers bros associates enterprises enterprise traders industries agencies \
         agency stores laboratories pharmacy clinic hotel government govt parishad vidyalaya \
         vishwavidyalaya nigam samiti panchayat \
         बैंक विश्वविद्यालय महाविद्यालय विद्यालय कॉलेज स्कूल अस्पताल चिकित्सालय संस्थान ट्रस्ट न्यास \
         फाउंडेशन सोसायटी सोसाइटी संघ निगम कॉर्पोरेशन कॉरपोरेशन परिषद समिति आयोग बोर्ड प्राधिकरण न्यायालय \
         पंचायत सरकार संस एसोसिएट्स एंटरप्राइजेज इंटरप्राइजेज एंटरप्राइज ट्रेडर्स इंडस्ट्रीज एजेंसी एजेंसीज़ \
         स्टोर्स स्टोर",
        Role::Kind,
    ),
    ("ministry department dept मंत्रालय विभाग", Role::Office),
    ("company firm कंपनी फर्म", Role::KindOrLabel),
    (
        "vendor supplier seller organisation organization employer विक्रेता संस्था संगठन नियोक्ता",
        Role::Label,
    ),
    ("sold", Role::Sold),
    ("by", Role::By),
    ("name नाम", Role::Name),
    ("messrs मेसर्स मैसर्स", Role::Firm),
    (
        "a an the to from dear dated date with for at in on between our your my his her their its \
         this that these those invoice bill receipt tax pay paid payable payee please contact visit \
         call and or if when where while after before under per as is are was were be we you he she \
         they it i no not all any each every some both either such total amount subject ref reference \
         regarding re account customer client buyer billed ship shipped deliver delivered mr mrs ms \
         dr shri smt sri kumari also however therefore thus hence since until via about over into \
         said will shall may must can page order purchase quotation statement notice agreement \
         address phone email website thank thanks welcome only yesterday today tomorrow monday \
         tuesday wednesday thursday friday saturday sunday neft rtgs imps upi ach ecs nach",
        Role::Lead,
    ),
    (
        "savings saving current public high higher primary secondary senior junior middle \
         nursery general other another same new old local rural urban central state national \
         international nationalised scheduled cooperative commercial managing executive joint \
         holding parent insurance trading working sub standing steering supreme district \
         municipal registered listed unlisted",
        Role::General,
    ),
    (
        "accounts branch details directors trustees management governors \
         appeal manager holiday transfer edition time period offer liability stock number code \
         members representative",
        Role::After,
    ),
    (
        "का की के को में से ने पर तक और या व एवं तथा है हैं था थी थे हो होगा होगी होंगे कि जो यह वह ये वे इस \
         उस इन उन किसी कोई हर सभी सब कुछ एक अपने अपनी अपना हमारे हमारी हमारा मेरे मेरी मेरा आपके आपकी आपका \
         हम हमने मैं मैंने आप आपने उन्होंने उसने इसने तुम द्वारा लिए लिये साथ बाद पहले यहाँ वहाँ जब तब अब आज कल \
         श्री श्रीमती सुश्री डॉ दिनांक प्रति निजी सरकारी बड़े बड़ी बड़ा नए नई नया पुराने पुरानी पुराना स्थानीय \
         उक्त संबंधित दूसरे दूसरी अन्य कर करके किया गया गई गए नहीं न ही भी तो पास प्रिय माननीय \
         राज्य केंद्र बिल रसीद कुल राशि पता विषय पत्र",
        Role::Stop,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn conflicts<T: PartialEq + Copy>(words: impl Iterator<Item = (String, T)>) -> Vec<String> {
        let mut seen: HashMap<String, T> = HashMap::new();
        words
            .filter(|(word, _)| !word.is_empty())
            .filter_map(|(word, meaning)| match seen.insert(word.clone(), meaning) {
                Some(before) if before != meaning => Some(word),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn no_word_has_two_meanings_in_one_list() {
        assert_eq!(conflicts(senses()), Vec::<String>::new());
        assert_eq!(conflicts(roles()), Vec::<String>::new());
    }

    #[test]
    fn every_hindi_number_is_there_once() {
        let mut room = String::new();
        for (words, number) in HINDI_NUMBERS.iter().zip(1..) {
            for word in words.split(' ') {
                assert_eq!(look_up(word, &mut room).0, Sense::Small(number), "{word}");
            }
        }
    }

    #[test]
    fn spellings_of_one_word_are_equal() {
        let mut room = String::new();
        for (word, month) in [
            ("फ़रवरी", 2),
            ("\u{95e}रवरी", 2),
            ("सितम्बर", 9),
            ("सितंबर", 9),
            ("अक्\u{200d}टूबर", 10),
            ("नवम्बर", 11),
            ("AUGUST", 8),
        ] {
            let sense = Sense::Month {
                month,
                short: false,
            };
            assert_eq!(look_up(word, &mut room).0, sense, "{word}");
        }
        assert_eq!(look_up("करोड़", &mut room), look_up("करोड", &mut room));
        assert_eq!(look_up("कम्पनी", &mut room), look_up("कंपनी", &mut room));
        assert_ne!(look_up("कंपनी", &mut room).1, Role::None);
    }
}
