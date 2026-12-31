mod common;
use common::{check, names};

#[test]
fn legal_forms() {
    check(
        names,
        &[
            (
                "sold by Harbour Print Pvt. Ltd.",
                &["Harbour Print Pvt. Ltd = legal"],
            ),
            (
                "Harbour Print Private Limited",
                &["Harbour Print Private Limited = legal"],
            ),
            (
                "HARBOUR PRINT PRIVATE LIMITED",
                &["HARBOUR PRINT PRIVATE LIMITED = legal"],
            ),
            (
                "from Harbour Print (India) Pvt Ltd, Pune",
                &["Harbour Print (India) Pvt Ltd = legal"],
            ),
            (
                "from Harbour Print (P) Ltd",
                &["Harbour Print (P) Ltd = legal"],
            ),
            ("with J.K. Harbour Ltd", &["J.K. Harbour Ltd = legal"]),
            ("with 3M India Limited", &["3M India Limited = legal"]),
            ("with Harbour, Inc.", &["Harbour, Inc = legal"]),
            ("with Harbour & Sons LLP", &["Harbour & Sons LLP = legal"]),
            ("with HDFC Bank Limited", &["HDFC Bank Limited = legal"]),
            (
                "with Sharma's Kitchen Pvt Ltd",
                &["Sharma's Kitchen Pvt Ltd = legal"],
            ),
            (
                "TAX INVOICE HARBOUR PRINT LLP",
                &["HARBOUR PRINT LLP = legal"],
            ),
            (
                "Harbour Print\nPrivate Limited",
                &["Harbour Print\nPrivate Limited = legal"],
            ),
            ("NEFT Harbour Ltd", &["Harbour Ltd = legal"]),
            // The start is not certain.
            (
                "02-04-26 Transferred Harbour Ltd",
                &["Transferred Harbour Ltd = legal?"],
            ),
            (
                "Visiting Harbour Ltd is easy",
                &["Visiting Harbour Ltd = legal?"],
            ),
            (
                "Harbour Print and City Broadband Ltd",
                &["City Broadband Ltd = legal?"],
            ),
            (
                "we met Harbour\nPrint Private Limited",
                &["Print Private Limited = legal?"],
            ),
        ],
    );
}

#[test]
fn kinds() {
    check(
        names,
        &[
            ("at HDFC Bank today", &["HDFC Bank = kind?"]),
            (
                "the State Bank of India, Pune",
                &["State Bank of India = kind?"],
            ),
            ("Reserve Bank of India", &["Reserve Bank of India = kind?"]),
            ("the University of Delhi", &["University of Delhi = kind?"]),
            (
                "Ministry of Health and Family Welfare",
                &["Ministry of Health and Family Welfare = kind?"],
            ),
            ("Government of India", &["Government of India = kind?"]),
            (
                "Indian Institute of Technology Bombay",
                &["Indian Institute of Technology Bombay = kind?"],
            ),
            (
                "Life Insurance Corporation of India",
                &["Life Insurance Corporation of India = kind?"],
            ),
            ("Bank of Baroda and Rahul", &["Bank of Baroda = kind?"]),
            ("Gupta and Sons", &["Gupta and Sons = kind?"]),
            ("Contact HDFC Bank", &["HDFC Bank = kind?"]),
        ],
    );
}

#[test]
fn marks_and_labels() {
    check(
        names,
        &[
            ("M/s Harbour Print, Pune", &["Harbour Print = firm?"]),
            ("M/s. Harbour Traders", &["Harbour Traders = kind?"]),
            (
                "M/s. Harbour Print Pvt Ltd",
                &["Harbour Print Pvt Ltd = legal"],
            ),
            (
                "Vendor: Harbour Print\nDate: 5",
                &["Harbour Print = label?"],
            ),
            ("Company name: Harbour Print", &["Harbour Print = label?"]),
            ("Sold by: City Broadband", &["City Broadband = label?"]),
            ("मेसर्स शर्मा प्रिंट, पुणे", &["शर्मा प्रिंट = firm?"]),
            ("कंपनी का नाम: शर्मा प्रिंट", &["शर्मा प्रिंट = label?"]),
        ],
    );
}

#[test]
fn hindi_names() {
    check(
        names,
        &[
            ("हमने शर्मा ट्रेडर्स से लिया", &["शर्मा ट्रेडर्स = kind?"]),
            ("ग्राम सहकारी बैंक का पत्र", &["ग्राम सहकारी बैंक = kind?"]),
            (
                "शर्मा प्रिंट प्राइवेट लिमिटेड ने",
                &["शर्मा प्रिंट प्राइवेट लिमिटेड = legal?"],
            ),
            ("शर्मा प्रिंट प्रा. लि. ने", &["शर्मा प्रिंट प्रा. लि = legal?"]),
            ("शर्मा प्रिंट प्रा० लि० ने", &["शर्मा प्रिंट प्रा० लि = legal?"]),
            ("यह दिल्ली विश्वविद्यालय है", &["दिल्ली विश्वविद्यालय = kind?"]),
            ("भारतीय स्टेट बैंक", &["भारतीय स्टेट बैंक = kind?"]),
            ("बैंक ऑफ बड़ौदा में", &["बैंक ऑफ बड़ौदा = kind?"]),
            ("HDFC बैंक में", &["HDFC बैंक = kind?"]),
            (
                "स्वास्थ्य एवं परिवार कल्याण मंत्रालय",
                &["स्वास्थ्य एवं परिवार कल्याण मंत्रालय = kind?"],
            ),
            ("भारत सरकार", &["भारत सरकार = kind?"]),
        ],
    );
}

#[test]
fn ordinary_words_are_not_names() {
    for text in [
        "the bank is closed",
        "Bank",
        "The Bank",
        "Our Company",
        "Savings Bank Account",
        "Private Limited",
        "Limited",
        "Board of Directors",
        "for a limited time",
        "Harbour Limited Edition",
        "Public School",
        "Rahul Sharma",
        "इस बैंक में",
        "बैंक में",
        "राज्य सरकार",
        "किसी स्कूल में",
        "एक कंपनी",
        "M/s",
        "Vendor:",
        "vendor list",
    ] {
        let found = names(text);
        assert!(found.is_empty(), "{text:?} {found:?}");
    }
}
