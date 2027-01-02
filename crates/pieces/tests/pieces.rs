use neofile_pieces::{Kind, PIECE, Passage, Piece, pieces};

fn passage(id: i64, kind: Kind, text: &str) -> Passage<'_> {
    Passage {
        id,
        kind,
        number: Some(id),
        label: None,
        inside: None,
        text,
    }
}

fn texts(pieces: &[Piece]) -> Vec<&str> {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

fn one(text: &str) -> String {
    let made = pieces(&[passage(1, Kind::Page, text)]);
    assert_eq!(made.len(), 1);
    made[0].text.clone()
}

#[test]
fn a_word_split_at_the_end_of_a_line_is_whole_again() {
    assert_eq!(
        one("The insur-\nance, which ends"),
        "The insurance,\nwhich ends"
    );
    // The document itself says how it is written.
    assert_eq!(
        one("A well-known firm.\nIt is well-\nknown here."),
        "A well-known firm.\nIt is well-known\nhere."
    );
    for other in [
        "pre-\nand later",
        "from 2024-\nonwards",
        "Plan A-\nbig",
        "North-\nEast",
    ] {
        assert_eq!(one(other), other);
    }
}

#[test]
fn equal_words_are_written_the_same() {
    assert_eq!(
        one("The o\u{fb03}ce  has\u{a0}5 \u{fb01}les\u{ad}."),
        "The office has 5 files."
    );
    assert_eq!(one("ＡＢＣ　１２３"), "ABC 123");
    // Hindi needs its joiners.
    assert_eq!(one("क्\u{200d}ष क्षमा"), "क्\u{200d}ष क्षमा");
}

#[test]
fn a_header_stays_once_and_page_numbers_go() {
    let pages: Vec<String> = (1..=4)
        .map(|page| {
            format!(
                "Harbour Print Ltd\nWeek {page} of training\nNet pay {}00\nPage {page} of 4",
                page * 7
            )
        })
        .collect();
    let all: Vec<Passage> = (1..)
        .zip(&pages)
        .map(|(id, text)| passage(id, Kind::Page, text))
        .collect();
    let made = pieces(&all);
    assert_eq!(
        made[0].text,
        "Harbour Print Ltd\nWeek 1 of training\nNet pay 700"
    );
    // A sum in the same place on each page is not a page number.
    assert_eq!(made[3].text, "Week 4 of training\nNet pay 2800");
    assert_eq!(
        (made[3].first, made[3].last, made[3].number),
        (4, 4, Some(4))
    );
    // Two pages say nothing about what repeats.
    assert!(pieces(&all[..2])[1].text.starts_with("Harbour"));
}

#[test]
fn rows_say_what_their_cells_are() {
    let sheet = [
        "Flats 2026",
        "Tenant\tRent\tSince",
        "Asha\t1,200\t2024-01-05",
        "\t900",
        "Ravi\t1,100\t2025-02-01\textra",
    ];
    let all: Vec<Passage> = (1..)
        .zip(sheet)
        .map(|(id, text)| Passage {
            label: Some("Rents"),
            ..passage(id, Kind::Row, text)
        })
        .collect();
    let made = pieces(&all);
    assert_eq!(
        texts(&made),
        [
            "Flats 2026\nTenant | Rent | Since\nTenant: Asha; Rent: 1,200; Since: 2024-01-05\nRent: 900\nRavi | 1,100 | 2025-02-01 | extra"
        ]
    );
    assert_eq!(made[0].heading.as_deref(), Some("Rents"));
    // Not clear that the first row is a header.
    let names = ["Asha\tDelhi", "Ravi\tPune"];
    let all: Vec<Passage> = (1..)
        .zip(names)
        .map(|(id, text)| passage(id, Kind::Row, text))
        .collect();
    assert_eq!(texts(&pieces(&all)), ["Asha | Delhi\nRavi | Pune"]);
}

#[test]
fn pieces_end_with_a_sentence_and_repeat_the_last() {
    let text: String = (1..=40)
        .map(|n| format!("Sentence number {n} of this long text is here. "))
        .collect();
    let all = [passage(1, Kind::Lines, &text)];
    let made = pieces(&all);
    assert!(made.len() >= 2);
    for piece in &made {
        assert!(
            piece.text.len() <= PIECE
                && piece.text.ends_with('.')
                && piece.text.starts_with("Sentence")
        );
    }
    let last = made[0].text.rsplit_once(". ").unwrap().1;
    assert!(made[1].text.starts_with(last));
    for n in 1..=40 {
        assert!(
            made.iter()
                .any(|piece| piece.text.contains(&format!("number {n} of")))
        );
    }
}

#[test]
fn neighbours_join_only_under_the_same_heading() {
    let paragraph = |id, label, text| Passage {
        label: Some(label),
        ..passage(id, Kind::Paragraph, text)
    };
    let made = pieces(&[
        paragraph(1, "Rent", "Rent"),
        paragraph(2, "Rent", "It is 500 pounds."),
        paragraph(3, "Keys", "There are two."),
    ]);
    assert_eq!(texts(&made), ["Rent\nIt is 500 pounds.", "There are two."]);
    assert_eq!((made[0].first, made[0].last), (1, 2));
    assert_eq!(
        (&made[0].heading, made[1].heading.as_deref()),
        (&None, Some("Keys"))
    );
}

#[test]
fn a_piece_knows_its_line() {
    let text = format!(
        "{}\nThe key is under the mat.",
        vec!["A line that is full of words and goes on"; 30].join("\n")
    );
    let made = pieces(&[Passage {
        number: Some(10),
        ..passage(1, Kind::Lines, &text)
    }]);
    let last = made.last().unwrap();
    let line = usize::try_from(last.number.unwrap()).unwrap() - 10;
    assert_eq!(last.text.lines().next(), text.lines().nth(line));
    assert!(last.text.ends_with("mat."));
}

#[test]
fn code_is_kept_as_it_is() {
    let code = "fn a() {\n    let x = 1;\n\n    b(x-\n      1);\n}";
    let made = pieces(&[passage(1, Kind::Code, code)]);
    assert_eq!(
        made[0].text,
        "fn a() {\n    let x = 1;\n    b(x-\n      1);\n}"
    );
}

#[test]
fn nothing_is_lost_or_endless_in_odd_text() {
    for odd in [
        "x".repeat(9_000),
        "नमस्ते".repeat(900),
        "語。".repeat(3_000),
        "a. B".repeat(3_000),
        " \n\t- ".repeat(900),
        "a\tb".repeat(2_000),
    ] {
        for kind in [
            Kind::Page,
            Kind::Row,
            Kind::Lines,
            Kind::Code,
            Kind::Alone,
            Kind::Paragraph,
        ] {
            let made = pieces(&[passage(1, kind, &odd), passage(2, kind, &odd)]);
            assert!(made.iter().all(|piece| piece.text.len() <= PIECE));
            let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
            let kept: usize = made.iter().map(|piece| letters(&piece.text)).sum();
            assert!(kept >= 2 * letters(&odd));
        }
    }
    assert!(pieces(&[]).is_empty());
}
