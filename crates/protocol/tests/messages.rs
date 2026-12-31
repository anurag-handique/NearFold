use nearfold_protocol::*;

const SECRET: &str = "Quillfeather\nLedger \"7\"";

fn items() -> Vec<Item> {
    let name = || Name(SECRET.to_owned());
    let places = [
        Place::Heading {
            heading: Some(name()),
            first: 1,
            last: 2,
        },
        Place::Section {
            heading: Some(name()),
            paragraph: 3,
        },
        Place::SheetRow {
            sheet: name(),
            row: 4,
        },
        Place::Slide {
            number: 5,
            title: Some(name()),
            notes: true,
        },
        Place::Page {
            number: 6,
            confidence: Some(81.5),
            problem: Some(PageProblem::TextLimit),
        },
    ];
    let entry = ZipEntry {
        name: name(),
        size: u64::MAX,
        packed: 1,
        modified: None,
        utc: true,
        folder: false,
        encrypted: false,
        nested: false,
        link: false,
        unsafe_name: true,
    };
    places
        .into_iter()
        .map(|place| {
            Item::Text(Part {
                place,
                text: SECRET.to_owned(),
            })
        })
        .chain([
            Item::Entry(entry),
            Item::Inside(name()),
            Item::Table(Table {
                place: TablePlace::Sheet {
                    sheet: name(),
                    range: "A1:B2".into(),
                    name: Some(name()),
                },
                columns: 2,
                merged: true,
                nested: false,
                uncalculated: 1,
                truncated: false,
                doubt: Some(TableDoubt::Gaps),
            }),
            Item::Rows(Rows(vec![vec![SECRET.to_owned(), String::new()]])),
            Item::Bytes {
                number: 3,
                bytes: Bytes(SECRET.as_bytes().to_vec()),
            },
            Item::ItemEnd {
                number: 3,
                failure: Some(Failure::Damaged),
            },
        ])
        .collect()
}

#[test]
fn a_message_is_one_line_and_comes_back_unchanged() {
    let reply = Reply::Items {
        id: 7,
        items: items(),
    };
    let mut line = Vec::new();
    write_line(&mut line, &reply).unwrap();
    assert_eq!(line.iter().filter(|&&byte| byte == b'\n').count(), 1);
    assert_eq!(read_line(&mut &line[..], 1 << 20), Some(reply));
}

#[test]
fn cut_off_overlong_and_unknown_messages_are_refused() {
    let read = |bytes: &[u8], longest| read_line::<Reply>(&mut &bytes[..], longest);
    assert_eq!(read(b"\"ready\"\n", 100), Some(Reply::Ready));
    assert_eq!(read(b"\"ready\"", 100), None);
    assert_eq!(read(b"\"ready\"\n", 7), None);
    assert_eq!(read(b"\"run\"\n", 100), None);
    assert_eq!(read(b"\xff\n", 100), None);
    assert_eq!(read(b"", 100), None);
}

#[test]
fn debug_output_holds_nothing_from_the_document() {
    let shown = format!("{:?}", items());
    assert!(!shown.contains("Quill") && !shown.contains("Ledger"));
}

#[test]
fn failure_codes_match_the_messages() {
    let failure = Failure::SuspiciousCompression;
    let mut line = Vec::new();
    write_line(&mut line, &failure).unwrap();
    assert_eq!(line, format!("\"{}\"\n", failure.code()).as_bytes());
}
