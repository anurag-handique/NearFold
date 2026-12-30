//! Text in unusual encodings and shapes.

use crate::Category::{Control, DeepNesting, Encoding};
use crate::Expected::{Read, ReadOrRefuse};
use crate::{Format, HostileFile, ORDINARY};

/// Letters beyond plain English, in four scripts.
const LETTERS: &str = "café नमस्ते 日本語 🎉";

/// Path, bytes, description, safe result, and the text that must be found.
type Row<'a> = (&'static str, Vec<u8>, &'a str, &'a str, &'a [&'a str]);

fn utf16(text: &str, bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    text.encode_utf16().flat_map(bytes).collect()
}

fn utf32(text: &str) -> Vec<u8> {
    text.chars()
        .flat_map(|letter| u32::from(letter).to_le_bytes())
        .collect()
}

pub fn add(files: &mut Vec<HostileFile>) {
    let text = format!("{ORDINARY}\n{LETTERS}\n");
    let little = u16::to_le_bytes;
    let mark = |mark: &[u8], bytes: Vec<u8>| [mark, &bytes].concat();
    let line = ORDINARY.as_bytes();
    let good = |bytes: &[u8]| [line, b"\n", bytes, b"\n", line, b"\n"].concat();
    let all = "All letters are correct.";
    let guess = "The text with the right letters, or marked as a guess, or a clean error.";
    let replaced = "The ordinary lines are read. The invalid bytes are replaced and that is reported. \
                    They are never dropped silently.";
    let plain = &[ORDINARY][..];
    let both = &[ORDINARY, LETTERS][..];

    let list: Vec<Row> = vec![
        ("text/utf-8-mark.txt", mark(b"\xef\xbb\xbf", text.clone().into()), "UTF-8 with a mark at the start.",
         "All letters are correct, and the mark is not part of the text.", both),
        ("text/utf-16-little.txt", mark(b"\xff\xfe", utf16(&text, little)), "UTF-16 as Windows writes it.", all, both),
        ("text/utf-16-big.txt", mark(b"\xfe\xff", utf16(&text, u16::to_be_bytes)), "UTF-16 with the bytes in the other order.", all, both),
        ("text/utf-16-no-mark.txt", utf16(&text, little), "UTF-16 that does not say so.", guess, &[]),
        ("text/utf-32.txt", mark(b"\xff\xfe\0\0", utf32(&text)), "UTF-32. Its mark starts like that of UTF-16.", guess, &[]),
        ("text/utf-16-odd-length.txt", mark(b"\xff\xfe", [utf16(ORDINARY, little), vec![0x41]].concat()),
         "UTF-16 with half a letter at the end.", replaced, plain),
        ("text/utf-16-half-pair.txt", mark(b"\xff\xfe", [utf16(ORDINARY, little), vec![0, 0xd8, 0x20, 0]].concat()),
         "UTF-16 with the first half of an emoji and no second half.", replaced, plain),
        ("text/windows-1252.txt", good(b"caf\xe9 \x80 20 \x93quoted\x94"), "The old Western European encoding, which does not say what it is.",
         "The ordinary lines are read. The other letters are a guess and marked as one.", plain),
        ("text/shift-jis.txt", good(b"\x93\xfa\x96\x7b\x8c\xea \x93\xfa\x96\x7b\x8c\xea"), "The old Japanese encoding, which does not say what it is.",
         "The ordinary lines are read. The other letters are a guess and marked as one.", plain),
        ("text/invalid-utf-8.txt", good(&["नमस्ते ".as_bytes(), b"\xc3\x28\xff"].concat()),
         "Mostly UTF-8, with a few bytes that are not.", "The ordinary lines are read, and the rest is replaced or marked as a guess.", plain),
        ("text/overlong-utf-8.txt", good(b"..\xc0\xaf..\xc0\xaf"), "A slash written in a longer form, which UTF-8 forbids.",
         "The ordinary lines are read. The long form does not become a slash.", plain),
        ("text/zero-bytes.txt", good(b"before\0\0\0after"), "Text with zero bytes in it.",
         "The text on both sides, or a clean error: not text. It is never cut silently at the first zero.", &[]),
        ("text/control-characters.txt", good(b"\x1b[2J\x1b[31mred\x07\x08\x08"), "Codes that clear or colour a terminal.",
         "Read, or a clean error. The codes have no effect where the text is shown.", &[]),
        ("text/reading-direction.txt", good("safe \u{202e}desrever\u{202c} \u{2066}apart\u{2069}".as_bytes()),
         "Characters that turn the reading direction.", "Read. A snippet cannot turn the text around it.", plain),
        ("text/stacked-accents.txt", good(format!("e{}", "\u{301}".repeat(5_000)).as_bytes()), "One letter with 5,000 accents.",
         "Read. Nothing cuts a letter in half or crashes, and a snippet stays inside its row.", plain),
        ("text/old-mac-lines.txt", format!("{ORDINARY}\rsecond line\rthird line").into(), "Lines that end as on very old Macs.",
         "Read as three lines.", plain),
        ("text/one-long-line.txt", format!("{ORDINARY} {}", "word ".repeat(12_000)).into(), "One line of 60 KB.",
         "Read. A snippet shows only a part of the line.", plain),
        ("text/open-quote.csv", format!("name,note\n{ORDINARY},\"never closed\n{}", "a,b\n".repeat(2_000)).into(),
         "A quote that is never closed, so that all further rows seem to be one cell.", "Read, with bounded memory.", plain),
        ("text/formulas.csv", format!("name,value\n{ORDINARY},=1+1\nlink,\"=HYPERLINK(\"\"http://nearfold.invalid\"\")\"\n").into(),
         "Cells that a spreadsheet would run as formulas.", "Read as text. Nothing is calculated and no address is contacted.", plain),
        ("text/markup.md", format!("{ORDINARY}\n\n<img src=x onerror=\"nearfold()\"> <script>nearfold()</script> [link](javascript:nearfold())\n").into(),
         "Markdown with HTML and scripts that call a function that does not exist.", "Read as text. A preview shows the tags or leaves them out, and runs nothing.", plain),
        ("text/deep.json", format!("{}\"{ORDINARY}\"{}", "[".repeat(20_000), "]".repeat(20_000)).into(),
         "20,000 lists inside each other.", "Read as text. If it is parsed, a depth limit stops it before the stack runs out.", plain),
        ("text/deep.html", format!("{}{ORDINARY}{}", "<div>".repeat(5_000), "</div>".repeat(5_000)).into(),
         "5,000 blocks inside each other.", "Read as text. If it is parsed, a depth limit stops it before the stack runs out.", plain),
        ("text/deep-quotes.md", format!("{} {ORDINARY}\n", ">".repeat(20_000)).into(),
         "Markdown with 20,000 quotes inside each other.", "Read. The stack does not run out.", plain),
    ];
    files.push(
        HostileFile::new(
            "text/ordinary.txt",
            Control,
            Format::Text,
            text.clone(),
            "Ordinary UTF-8 text in four scripts.",
            Read,
            all,
        )
        .text(both),
    );
    for (path, bytes, description, safe, found) in list {
        let category = if path.starts_with("text/deep") {
            DeepNesting
        } else {
            Encoding
        };
        let expected = if found.is_empty() { ReadOrRefuse } else { Read };
        files.push(
            HostileFile::new(
                path,
                category,
                Format::Text,
                bytes,
                description,
                expected,
                safe,
            )
            .text(found),
        );
    }
}
