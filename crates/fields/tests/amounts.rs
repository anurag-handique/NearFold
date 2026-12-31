mod common;
use common::{amounts, check};

#[test]
fn rupees_in_digits() {
    check(
        amounts,
        &[
            ("₹500", &["₹500 = Rs 500"]),
            ("Total: ₹ 1,23,456.78.", &["₹ 1,23,456.78 = Rs 123456.78"]),
            ("₹1,234,567", &["₹1,234,567 = Rs 1234567"]),
            ("Rs. 5,000/- only", &["Rs. 5,000/- = Rs 5000"]),
            ("Rs.500", &["Rs.500 = Rs 500"]),
            ("Rs500", &["Rs500 = Rs 500"]),
            ("rs 99.50", &["rs 99.50 = Rs 99.5"]),
            ("INR 45,000.00", &["INR 45,000.00 = Rs 45000"]),
            ("Rs.: 500", &["Rs.: 500 = Rs 500"]),
            ("5,000/-", &["5,000/- = Rs 5000"]),
            ("500 rupees", &["500 rupees = Rs 500"]),
            (
                "500 rupees and 50 paise",
                &["500 rupees and 50 paise = Rs 500.5"],
            ),
            ("75 paise", &["75 paise = Rs 0.75"]),
            ("-₹500", &["-₹500 = Rs -500"]),
            ("₹-500", &["₹-500 = Rs -500"]),
            ("Refund ₹0", &["₹0 = Rs 0"]),
            ("$1,200.50", &["$1,200.50 = $ 1200.5"]),
            ("US$ 5 million", &["US$ 5 million = $ 5000000"]),
            ("€12 and £9.99", &["€12 = EUR 12", "£9.99 = GBP 9.99"]),
            (
                "Qty 3 Rs 500 Rs 1,500",
                &["Rs 500 = Rs 500", "Rs 1,500 = Rs 1500"],
            ),
        ],
    );
}

#[test]
fn lakh_and_crore() {
    check(
        amounts,
        &[
            ("₹2.5 lakh", &["₹2.5 lakh = Rs 250000"]),
            ("₹5 lac", &["₹5 lac = Rs 500000"]),
            ("Rs 1.25 crore", &["Rs 1.25 crore = Rs 12500000"]),
            ("₹2 crore 50 lakh", &["₹2 crore 50 lakh = Rs 25000000"]),
            ("₹3 lakh crore", &["₹3 lakh crore = Rs 3000000000000"]),
            (
                "5 lakh 25 thousand 500 rupees",
                &["5 lakh 25 thousand 500 rupees = Rs 525500"],
            ),
            (
                "₹5 crore 5 lakh 5 thousand 5 hundred",
                &["₹5 crore 5 lakh 5 thousand 5 hundred = Rs 50505500"],
            ),
            ("₹500crore", &["₹500crore = Rs 5000000000"]),
            ("₹5L", &["₹5L = Rs 500000"]),
            ("₹50K", &["₹50K = Rs 50000"]),
            ("₹1.5 Cr", &["₹1.5 Cr = Rs 15000000"]),
            ("₹5\nlakh", &["₹5\nlakh = Rs 500000"]),
            ("₹5 lakh 2026", &["₹5 lakh = Rs 500000"]),
            // It may count people.
            ("5 lakh people", &["5 lakh = none 500000"]),
            ("40 thousand people", &[]),
        ],
    );
}

#[test]
fn hindi_amounts() {
    check(
        amounts,
        &[
            ("45,000 रुपये का क़र्ज़", &["45,000 रुपये = Rs 45000"]),
            ("₹५,००० दिए", &["₹५,००० = Rs 5000"]),
            ("रु. 500", &["रु. 500 = Rs 500"]),
            ("रु० 1,50,000", &["रु० 1,50,000 = Rs 150000"]),
            ("रु०५००", &["रु०५०० = Rs 500"]),
            ("रुपये 750", &["रुपये 750 = Rs 750"]),
            ("2.5 लाख रुपये", &["2.5 लाख रुपये = Rs 250000"]),
            ("3 करोड़ 20 लाख रुपए", &["3 करोड़ 20 लाख रुपए = Rs 32000000"]),
            (
                "5 लाख 25 हज़ार 500 रुपये",
                &["5 लाख 25 हज़ार 500 रुपये = Rs 525500"],
            ),
            ("पाँच सौ रुपये", &["पाँच सौ रुपये = Rs 500"]),
            (
                "पच्चीस हजार पांच सौ रुपये",
                &["पच्चीस हजार पांच सौ रुपये = Rs 25500"],
            ),
            (
                "एक लाख तेईस हज़ार चार सौ छप्पन रुपये मात्र",
                &["एक लाख तेईस हज़ार चार सौ छप्पन रुपये = Rs 123456"],
            ),
            ("डेढ़ लाख रुपये", &["डेढ़ लाख रुपये = Rs 150000"]),
            ("ढाई करोड़ रुपये", &["ढाई करोड़ रुपये = Rs 25000000"]),
            ("साढ़े तीन लाख रुपये", &["साढ़े तीन लाख रुपये = Rs 350000"]),
            ("सवा दो सौ रुपये", &["सवा दो सौ रुपये = Rs 225"]),
            ("सवा लाख रुपये", &["सवा लाख रुपये = Rs 125000"]),
            ("पौने दो लाख रुपये", &["पौने दो लाख रुपये = Rs 175000"]),
            ("50 रुपये 25 पैसे", &["50 रुपये 25 पैसे = Rs 50.25"]),
            ("8 लाख लोग", &["8 लाख = none 800000"]),
            // "Several hundred" has no number.
            ("कई सौ रुपये", &[]),
        ],
    );
}

#[test]
fn english_words() {
    check(
        amounts,
        &[
            ("Rupees Five Lakh Only", &["Rupees Five Lakh = Rs 500000"]),
            (
                "Rupees One Lakh Twenty-Three Thousand Four Hundred and Fifty Six Only",
                &["Rupees One Lakh Twenty-Three Thousand Four Hundred and Fifty Six = Rs 123456"],
            ),
            (
                "Rupees Five Hundred and Fifty Paise Only",
                &["Rupees Five Hundred and Fifty Paise = Rs 500.5"],
            ),
            (
                "Rupees Ninety Nine and Paise Fifty Only",
                &["Rupees Ninety Nine and Paise Fifty = Rs 99.5"],
            ),
            (
                "two hundred crore rupees",
                &["two hundred crore rupees = Rs 2000000000"],
            ),
            (
                "five hundred twenty thousand rupees",
                &["five hundred twenty thousand rupees = Rs 520000"],
            ),
            ("One of two people", &[]),
        ],
    );
}

#[test]
fn unclear_amounts_are_not_guessed() {
    check(
        amounts,
        &[
            // Crore, or credit on a bank statement.
            ("₹500 Cr", &["₹500 Cr = Rs ? 500 | 5000000000"]),
            ("₹5,000.00 Cr", &["₹5,000.00 Cr = Rs ? 5000 | 50000000000"]),
            ("₹5 L", &["₹5 L = Rs ? 5 | 500000"]),
            ("€12,50", &["€12,50 = EUR ? 12.5 | 1250"]),
            ("€1.234", &["€1.234 = EUR ? 1.234 | 1234"]),
            ("€1.234,50", &["€1.234,50 = EUR 1234.5"]),
            ("₹5 000", &["₹5 = Rs ? 5 | 5000"]),
            (
                "₹5-10 lakh",
                &["₹5 = Rs ? 5 | 500000", "10 lakh = Rs 1000000"],
            ),
            (
                "5 to 10 lakh rupees",
                &["5 = Rs ? 5 | 500000", "10 lakh rupees = Rs 1000000"],
            ),
            (
                "5 से 10 लाख रुपये",
                &["5 = Rs ? 5 | 500000", "10 लाख रुपये = Rs 1000000"],
            ),
            (
                "दो तीन लाख रुपये",
                &["दो = Rs ? 2 | 200000", "तीन लाख रुपये = Rs 300000"],
            ),
            (
                "₹5-10 lakh 50 thousand",
                &["₹5 = Rs ? 5 | 500000", "10 lakh 50 thousand = Rs 1050000"],
            ),
            (
                "₹50,000 to 1 lakh",
                &["₹50,000 = Rs 50000", "1 lakh = Rs 100000"],
            ),
            ("₹0 Cr", &["₹0 Cr = Rs 0"]),
            ("₹500-1000", &["₹500 = Rs 500", "1000 = Rs 1000"]),
            ("₹100-₹500", &["₹100 = Rs 100", "₹500 = Rs 500"]),
        ],
    );
}

#[test]
fn other_numbers_are_not_amounts() {
    for text in [
        "500",
        "500 people",
        "Mrs 500",
        "hrs 500",
        "गुरु 500",
        "2 L milk",
        "₹",
        "₹1.2.3",
        "₹1,23",
        "₹12,3456",
        "Rs 1234567890123456789",
        "A-500/-",
        "5 pounds of rice",
        "Cr 500",
        "lakhs of rupees",
        "लाखों रुपये",
        "15 August 2026 रुपये",
        "[₹]",
    ] {
        let found = amounts(text);
        if text == "₹1,23" {
            assert_eq!(found, ["₹1,23 = Rs ? 1.23 | 123"]);
        } else if text.contains("August") {
            // The year is followed by a currency word, so it may be the amount.
            assert_eq!(found, ["2026 रुपये = Rs 2026"]);
        } else {
            assert!(found.is_empty(), "{text:?} {found:?}");
        }
    }
}

#[test]
fn dates_and_amounts_side_by_side() {
    let text = "15 Aug 2026 Rs 500";
    assert_eq!(common::dates(text), ["15 Aug 2026 = 2026-08-15"]);
    assert_eq!(amounts(text), ["Rs 500 = Rs 500"]);
    let text = "Rs. 12 May 2026";
    assert_eq!(common::dates(text), ["May 2026 = 2026-05"]);
    assert_eq!(amounts(text), ["Rs. 12 = Rs 12"]);
    let text = "31 मार्च 2026 रुपये 500";
    assert_eq!(common::dates(text), ["31 मार्च 2026 = 2026-03-31"]);
    assert_eq!(amounts(text), ["रुपये 500 = Rs 500"]);
}

#[test]
fn numbers_are_exact() {
    let fields = common::read("₹0.10 and ₹1,23,45,678.05 and ₹1.2345");
    let values: Vec<_> = fields
        .amounts
        .iter()
        .map(|amount| *amount.value.clear().expect("clear"))
        .collect();
    assert_eq!(values[0].hundredths(), Some(10));
    assert_eq!(values[1].hundredths(), Some(1_234_567_805));
    assert_eq!((values[2].digits(), values[2].places()), (12_345, 4));
    assert_eq!(values[2].hundredths(), None);
}
