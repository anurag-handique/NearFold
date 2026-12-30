//! DOC-02 and DOC-06: text, Markdown, CSV and code.

mod common;

use common::{pairs, parts, read, read_with};
use nearfold_extract_office::{Kind, Limits, Place, Reason, extract};
use std::io::Cursor;

fn encoded(encoding: &'static encoding_rs::Encoding, text: &str) -> Vec<u8> {
    let (bytes, _, lost) = encoding.encode(text);
    assert!(!lost);
    bytes.into_owned()
}

fn utf16(text: &str, little: bool) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| {
            if little {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            }
        })
        .collect()
}

#[test]
fn unicode_is_read_exactly() {
    let text = "Résumé\nनमस्ते दुनिया\n日本語 🎉";
    let with_mark = |mark: &[u8], bytes: Vec<u8>| [mark, &bytes].concat();
    for (bytes, name) in [
        (text.as_bytes().to_vec(), "UTF-8"),
        (with_mark(b"\xef\xbb\xbf", text.into()), "UTF-8"),
        (with_mark(b"\xff\xfe", utf16(text, true)), "UTF-16LE"),
        (with_mark(b"\xfe\xff", utf16(text, false)), "UTF-16BE"),
    ] {
        let (parts, summary) = read(&bytes, Kind::Text).unwrap();
        assert_eq!(parts, pairs(&[("Lines 1 to 3", text)]), "{name}");
        assert_eq!(summary.encoding, Some(name));
        assert!(!summary.encoding_guessed && !summary.replaced);
    }
    for little in [true, false] {
        let bytes = utf16("Plain words without a mark", little);
        assert_eq!(parts(&bytes, Kind::Text)[0].1, "Plain words without a mark");
    }
}

#[test]
fn older_encodings_are_guessed_and_say_so() {
    for (encoding, text) in [
        (
            encoding_rs::WINDOWS_1252,
            "Le café coûte 5 € à Genève, déjà réservé.",
        ),
        (
            encoding_rs::WINDOWS_1251,
            "Договор продлевается каждый год автоматически.",
        ),
        (
            encoding_rs::SHIFT_JIS,
            "契約は毎年自動的に更新されます。会議は来週です。",
        ),
        (encoding_rs::GBK, "合同每年自动续签，会议安排在下周举行。"),
        (
            encoding_rs::EUC_KR,
            "계약은 매년 자동으로 갱신됩니다. 회의는 다음 주입니다.",
        ),
    ] {
        let (parts, summary) = read(&encoded(encoding, text), Kind::Text).unwrap();
        assert_eq!(parts[0].1, text, "{}", encoding.name());
        assert!(summary.encoding_guessed);
    }
}

#[test]
fn a_few_damaged_bytes_do_not_change_the_encoding() {
    let mut bytes = "नमस्ते दुनिया, यह एक फ़ाइल है".as_bytes().to_vec();
    bytes.push(0xff);
    let (parts, summary) = read(&bytes, Kind::Text).unwrap();
    assert_eq!(parts[0].1, "नमस्ते दुनिया, यह एक फ़ाइल है\u{fffd}");
    assert!(summary.replaced && !summary.encoding_guessed);
}

#[test]
fn files_that_are_not_text_are_refused() {
    let noise: Vec<u8> = (0..4000_u32).map(|n| (n * 7919 % 251) as u8).collect();
    for bytes in [
        &b"before\0\0\0after\n"[..],
        b"\x7fELF\x02\x01\x01\0\0\0",
        &noise,
    ] {
        assert_eq!(read(bytes, Kind::Code).unwrap_err(), Reason::NotText);
    }
    assert_eq!(read(b"", Kind::Text).unwrap().0, []);
    assert_eq!(read(b" \n\n ", Kind::Text).unwrap().0, []);
}

#[test]
fn other_formats_named_as_text_are_refused() {
    // Without zero bytes, so that only the first bytes tell it from text in an old encoding.
    let pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n";
    let marked = [b"\xef\xbb\xbf\r\n", &pdf[..]].concat();
    for bytes in [
        &pdf[..],
        &marked,
        b"%PDF-1.7\nonly plain letters\n",
        b"\x89PNG\r\n\x1a\nabc",
        b"\xff\xd8\xff\xe1abc",
        b"\x1f\x8b\x08abc",
        b"PK\x03\x04abc",
    ] {
        for kind in [Kind::Text, Kind::Markdown, Kind::Csv, Kind::Code] {
            assert_eq!(read(bytes, kind).unwrap_err(), Reason::WrongType);
        }
    }
    for text in [
        "A file that starts with %PDF-1.4 is a PDF.",
        "%PDF- is the mark",
        "% PDF notes",
        "PK is a short name",
        "Rar! 7z",
    ] {
        assert_eq!(read(text.as_bytes(), Kind::Text).unwrap().0.len(), 1);
    }
}

/// Every word must be findable at the line that its piece claims.
#[test]
fn line_numbers_are_right_in_long_files() {
    for ending in ["\n", "\r\n", "\r"] {
        let mut lines: Vec<String> = (1..=5000)
            .map(|n| {
                if n % 7 == 0 {
                    String::new()
                } else {
                    format!("  word{n};")
                }
            })
            .collect();
        lines[2999] = format!("start{}end", "x".repeat(100_000));
        let bytes = lines.join(ending).into_bytes();
        let mut found = 0;
        extract(
            Cursor::new(bytes),
            Kind::Code,
            &Limits::default(),
            &|| false,
            &mut |part| {
                let &Place::Lines { first, last } = part.place else {
                    panic!()
                };
                assert!(part.text.len() <= 16 << 10);
                let count = part.text.matches('\n').count() as u64;
                assert_eq!(first + count, last);
                for (number, line) in (first..).zip(part.text.split('\n')) {
                    if let Some(word) = line.trim().strip_prefix("word") {
                        assert_eq!(word, format!("{number};"));
                        found += 1;
                    }
                }
            },
        )
        .unwrap();
        assert_eq!(found, 5000 - 5000 / 7 - 1);
    }
}

#[test]
fn markdown_names_its_section() {
    let text = "---\ntitle: Front\n---\nBefore.\n\n# One #\n\nText.\n```sh\n# not a heading\n```\n\
                Two\n---\nMore.\n\n- item\n---\n#hashtag\n### Last\n";
    let expected = pairs(&[
        ("Lines 1 to 4", "---\ntitle: Front\n---\nBefore."),
        (
            "Section \"One\"",
            "# One #\n\nText.\n```sh\n# not a heading\n```",
        ),
        (
            "Section \"Two\"",
            "Two\n---\nMore.\n\n- item\n---\n#hashtag",
        ),
        ("Section \"Last\"", "### Last"),
    ]);
    assert_eq!(parts(text.as_bytes(), Kind::Markdown), expected);
}

#[test]
fn csv_rows_are_counted_like_a_spreadsheet() {
    let text = "name,note\n\"Rao, A\",\"two\nlines\"\n\nBose,\"said \"\"yes\"\"\"\n";
    let expected = pairs(&[
        ("Row 1", "name\tnote"),
        ("Row 2", "Rao, A\ttwo lines"),
        ("Row 4", "Bose\tsaid \"yes\""),
    ]);
    assert_eq!(parts(text.as_bytes(), Kind::Csv), expected);

    for text in ["a;1,5\nb;2,5\n", "sep=;\na;1,5\nb;2,5\n", "a\t1,5\nb\t2,5"] {
        let expected = pairs(&[("Row 1", "a\t1,5"), ("Row 2", "b\t2,5")]);
        assert_eq!(parts(text.as_bytes(), Kind::Csv), expected, "{text:?}");
    }
}

#[test]
fn a_quote_that_never_closes_does_not_swallow_the_rest() {
    let expected = pairs(&[
        ("Row 1", "a\tb"),
        ("Row 2", "\"5 inch\tpipe"),
        ("Row 3", "c\td"),
    ]);
    assert_eq!(parts(b"a,b\n\"5 inch,pipe\nc,d\n", Kind::Csv), expected);
}

#[test]
fn limits_are_kept() {
    let limits = Limits {
        text_file_bytes: 10,
        ..Limits::default()
    };
    assert_eq!(
        read_with(b"eleven byte", Kind::Text, &limits).unwrap_err(),
        Reason::TooLarge
    );
    let limits = Limits {
        output_bytes: 7,
        ..Limits::default()
    };
    let (parts, summary) = read_with("ab नमस्ते".as_bytes(), Kind::Text, &limits).unwrap();
    // Cut between two characters, never inside one.
    assert_eq!(parts[0].1, "ab न");
    assert!(summary.truncated);
}

#[test]
fn kinds_follow_the_name() {
    for (name, kind) in [
        ("notes.TXT", Some(Kind::Text)),
        ("README.md", Some(Kind::Markdown)),
        ("data.tsv", Some(Kind::Csv)),
        ("main.rs", Some(Kind::Code)),
        ("Dockerfile", Some(Kind::Code)),
        (".gitignore", Some(Kind::Code)),
        ("macro.docm", Some(Kind::Word)),
        ("old.doc", Some(Kind::Word)),
        ("old.rtf", None),
        ("archive.zip", None),
        ("noextension", None),
        (".env", None),
        ("server.pem", None),
    ] {
        assert_eq!(Kind::from_name(name), kind, "{name}");
    }
}
