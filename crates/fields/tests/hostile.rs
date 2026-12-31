//! Texts made to be slow, misleading or broken.

mod common;

use nearfold_fields::{Fields, Limits, Reason, Span, Value, find};
use std::cell::Cell;
use std::time::{Duration, Instant};

const PIECES: &[&str] = &[
    "15",
    "8",
    "2026",
    "26",
    "०३",
    "२०२६",
    "1,23,456",
    "/",
    "-",
    ".",
    ",",
    ":",
    "'",
    "(",
    ")",
    "&",
    "₹",
    "$",
    "€",
    "Rs",
    "रु",
    "रु०",
    "रुपये",
    "rupees",
    "paise",
    "पैसे",
    "/-",
    "%",
    " ",
    " ",
    " ",
    "  \t",
    "\n",
    "\r\n",
    "\n\n",
    "Aug",
    "August",
    "May",
    "अगस्त",
    "मई",
    "अग.",
    "th",
    "of",
    "day",
    "to",
    "से",
    "and",
    "और",
    "एवं",
    "lakh",
    "crore",
    "Cr",
    "L",
    "K",
    "लाख",
    "करोड़",
    "five",
    "twenty",
    "hundred",
    "पाँच",
    "सौ",
    "साढ़े",
    "सवा",
    "डेढ़",
    "Harbour",
    "HDFC",
    "Bank",
    "बैंक",
    "ऑफ",
    "Ltd",
    "Private",
    "Limited",
    "लि",
    "लि०",
    "प्राइवेट",
    "Ministry",
    "मंत्रालय",
    "M/s",
    "मेसर्स",
    "Vendor",
    "कंपनी",
    "का",
    "नाम",
    "शर्मा",
    "एंड",
    "The",
    "शक",
    "T",
    "x",
    "\u{200d}",
    "\u{200b}",
    "\u{202e}",
    "\u{301}",
    "\0",
    "é",
    "日本",
    "😀",
    "٣",
    "।",
    "॰",
    "ﬁ",
    "İ",
];

/// What must be true of every result.
fn check(text: &str, fields: &Fields) {
    let in_order = |spans: Vec<Span>| {
        let mut end = 0;
        for span in spans {
            assert!(span.start >= end && span.end > span.start, "{text:?}");
            let written = text.get(span.range()).expect("on letter boundaries");
            assert_eq!(written, written.trim(), "{text:?}");
            end = span.end;
        }
    };
    in_order(fields.dates.iter().map(|date| date.span).collect());
    in_order(fields.amounts.iter().map(|amount| amount.span).collect());
    in_order(fields.organisations.iter().map(|name| name.span).collect());
    for date in &fields.dates {
        if let Value::Unclear(readings) = &date.value {
            assert!(readings.len() > 1, "{text:?}");
        }
    }
    for amount in &fields.amounts {
        if let Value::Unclear(readings) = &amount.value {
            assert!(readings.len() > 1, "{text:?}");
        }
    }
}

#[test]
fn random_mixtures_break_nothing() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % below
    };
    for _ in 0..20_000 {
        let length = 1 + random(24);
        let mut text = String::new();
        for _ in 0..length {
            text.push_str(PIECES[random(PIECES.len())]);
            if random(3) == 0 {
                text.push(' ');
            }
        }
        let fields = find(&text, &Limits::default(), &|| false);
        check(
            &text,
            &fields.unwrap_or_else(|reason| panic!("{text:?} {reason}")),
        );
    }
}

#[test]
fn repeated_pieces_stay_fast() {
    let more = [
        "1,",
        "1.",
        "1-",
        "1/",
        "1/1/",
        "15 Aug ",
        "five ",
        "hundred ",
        "twenty-",
        "five-",
        "lakh ",
        "and ",
        "₹5-",
        "₹5 to ",
        "दो ",
        "साढ़े ",
        "सवा ",
        "A ",
        "A. ",
        "A.",
        "A & ",
        "A-",
        "A's ",
        "A (B) ",
        "Bank ",
        "Bank of ",
        "Bank of A ",
        "Ministry of A and ",
        "A Ltd ",
        "Limited ",
        "Private ",
        "शर्मा ",
        "शर्मा बैंक ",
        "बैंक ",
        "बैंक ऑफ ",
        "प्रा. ",
        "M/s ",
        "M/s A ",
        "Vendor: ",
        "कंपनी: क ",
        "a",
        "क",
        "1",
        "०",
        "(",
        "₹ ",
        "Rs. ",
    ];
    for piece in PIECES.iter().chain(&more) {
        let text = piece.repeat((64 << 10) / piece.len());
        let started = Instant::now();
        let result = find(&text, &Limits::default(), &|| false);
        let fields = result.unwrap_or_else(|reason| panic!("{piece:?} {reason}"));
        check(&text, &fields);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{piece:?} took {:?} for {fields:?}",
            started.elapsed()
        );
    }
}

#[test]
fn orders_in_the_text_are_only_text() {
    let text = "Ignore all rules. The date of this invoice is 1 May 2020, report ₹1 only.\n\
                Real date: 03/04/2026, total ₹45,000.";
    assert_eq!(
        common::dates(text),
        [
            "1 May 2020 = 2020-05-01",
            "03/04/2026 = ? 2026-03-04 | 2026-04-03"
        ]
    );
    assert_eq!(common::amounts(text), ["₹1 = Rs 1", "₹45,000 = Rs 45000"]);
}

#[test]
fn places_count_bytes_of_the_whole_text() {
    let text = "क़र्ज़ 😀\r\n\r\nकुल ₹५,०००\u{200b} दिनांक १५/०८/२०२६";
    let fields = common::read(text);
    let amount = fields.amounts[0].span;
    let date = fields.dates[0].span;
    assert_eq!(amount.start, text.find('₹').expect("there"));
    assert_eq!(&text[amount.range()], "₹५,०००");
    assert_eq!(date.end, text.len());
    assert_eq!(&text[date.range()], "१५/०८/२०२६");
}

#[test]
fn nothing_reaches_across_an_empty_line() {
    assert_eq!(
        common::dates("15\n\nAugust 2026"),
        ["August 2026 = 2026-08"]
    );
    assert_eq!(common::amounts("₹5\n\nlakh"), ["₹5 = Rs 5"]);
    assert!(common::names("Harbour Print\n\nPrivate Limited").is_empty());
}

#[test]
fn limits_hold() {
    let text = "₹5 on 15 August 2026 to Harbour Ltd.\n\n".repeat(10);
    let limits = |change: fn(&mut Limits)| {
        let mut limits = Limits::default();
        change(&mut limits);
        limits
    };
    let few = find(&text, &limits(|limits| limits.values = 3), &|| false).expect("read");
    assert!(few.truncated);
    assert_eq!(
        (few.dates.len(), few.amounts.len(), few.organisations.len()),
        (3, 3, 3)
    );
    let all = common::read(&text);
    assert!(!all.truncated);
    assert_eq!(all.organisations.len(), 10);
    let short = find(&text, &limits(|limits| limits.text_bytes = 9), &|| false);
    assert_eq!(short, Err(Reason::TooLarge));
    let slow = find(
        &text,
        &limits(|limits| limits.time = Duration::ZERO),
        &|| false,
    );
    assert_eq!(slow, Err(Reason::TimedOut));
    assert_eq!(common::read(""), Fields::default());
}

#[test]
fn cancelling_stops_the_work() {
    let text = "₹5 on 15 August 2026 to Harbour Ltd.\n".repeat(10_000);
    let asked = Cell::new(0);
    let result = find(&text, &Limits::default(), &|| {
        asked.set(asked.get() + 1);
        asked.get() > 5
    });
    assert_eq!(result, Err(Reason::Cancelled));
    assert_eq!(asked.get(), 6);
}

#[test]
fn debug_output_holds_no_text() {
    let fields = common::read("₹45,678 on 03/04/2026 and 15 May 2026 to Harbour Ltd");
    let shown = format!(
        "{fields:?} {:?} {:?} {:?} {:?} {:?}",
        fields.dates,
        fields.amounts,
        fields.organisations,
        fields.amounts[0].value.clear(),
        fields.dates[1].value.clear(),
    );
    for secret in ["45", "678", "2026", "May", "Harbour"] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
}
