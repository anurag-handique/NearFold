use crate::Category::{Control, Damaged, DecompressionLimit, DeepNesting, Misleading, Reference};
use crate::Expected::{Read, ReadOrRefuse, Refuse};
use crate::{Category, Expected, Format, HostileFile, ORDINARY};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::io::Write;

const PIECES: &str = "A clean error, or the pages that can still be read.";

/// A PDF with one page. Objects: 1 catalog, 2 page tree, 3 page, 4 page content, 5 font.
#[derive(Clone)]
pub struct Pdf {
    objects: Vec<Vec<u8>>,
    /// Added to the trailer.
    pub trailer: String,
}

impl Pdf {
    pub fn page(content: &str) -> Self {
        let mut pdf = Self {
            objects: Vec::new(),
            trailer: String::new(),
        };
        pdf.set(1, "<< /Type /Catalog /Pages 2 0 R >>");
        pdf.set(2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        pdf.set(
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>",
        );
        pdf.set(4, stream("", content.as_bytes()));
        pdf.set(
            5,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        );
        pdf
    }

    /// Replaces object `number`, or adds it when it is the next one.
    pub fn set(&mut self, number: usize, body: impl Into<Vec<u8>>) {
        if number > self.objects.len() {
            assert_eq!(number, self.objects.len() + 1, "objects have no gaps");
            self.objects.push(Vec::new());
        }
        self.objects[number - 1] = body.into();
    }

    pub fn with(mut self, number: usize, body: impl Into<Vec<u8>>) -> Self {
        self.set(number, body);
        self
    }

    /// Everything before the cross-reference table, and where each object starts.
    fn body(&self) -> (Vec<u8>, Vec<usize>) {
        let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut starts = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            starts.push(out.len());
            out.extend(format!("{} 0 obj\n", index + 1).bytes());
            out.extend(object);
            out.extend(b"\nendobj\n");
        }
        (out, starts)
    }

    /// `place` can move the position that the table gives for each object.
    fn finish_with(&self, place: impl Fn(usize) -> usize) -> Vec<u8> {
        let (mut out, starts) = self.body();
        let table = out.len();
        let size = starts.len() + 1;
        out.extend(format!("xref\n0 {size}\n0000000000 65535 f \n").bytes());
        for start in starts {
            out.extend(format!("{:010} 00000 n \n", place(start)).bytes());
        }
        let extra = self.trailer.replace("{table}", &table.to_string());
        out.extend(
            format!("trailer\n<< /Size {size} /Root 1 0 R {extra} >>\nstartxref\n{table}\n%%EOF\n")
                .bytes(),
        );
        out
    }

    pub fn finish(&self) -> Vec<u8> {
        self.finish_with(|start| start)
    }
}

/// Page content that shows `text`, which must not contain brackets or backslashes.
pub fn show(text: &str) -> String {
    format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET")
}

/// A stream with its true length. `keys` go into its dictionary.
pub fn stream(keys: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {keys} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend(b"\nendstream");
    out
}

fn packed(pieces: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    for piece in pieces {
        encoder.write_all(&piece).expect("memory never fails");
    }
    encoder.finish().expect("memory never fails")
}

pub fn add(files: &mut Vec<HostileFile>) {
    let ordinary = Pdf::page(&show(ORDINARY));
    let good = ordinary.finish();
    let mut add = |path: &'static str,
                   category: Category,
                   bytes: Vec<u8>,
                   description: &str,
                   expected: Expected,
                   safe: &str| {
        let format = Format::Pdf;
        files.push(HostileFile::new(
            path,
            category,
            format,
            bytes,
            description,
            expected,
            safe,
        ));
        if expected == Read {
            files.last_mut().expect("just added").text = vec![ORDINARY.to_owned()];
        }
    };

    add(
        "pdf/ordinary.pdf",
        Control,
        good.clone(),
        "An ordinary PDF with one page.",
        Read,
        "The text is read, on page 1.",
    );
    add(
        "pdf/empty.pdf",
        Damaged,
        Vec::new(),
        "No bytes at all.",
        Refuse,
        "A clean error: not a PDF.",
    );
    add(
        "pdf/header-only.pdf",
        Damaged,
        b"%PDF-1.7\n".to_vec(),
        "The first line of a PDF and nothing else.",
        Refuse,
        "A clean error: damaged.",
    );
    add(
        "pdf/cut-in-half.pdf",
        Damaged,
        good[..good.len() / 2].to_vec(),
        "The first half of an ordinary PDF, as after an interrupted download.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "pdf/cut-before-end.pdf",
        Damaged,
        good[..good.len() - 30].to_vec(),
        "All objects are there, but the last lines are missing.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "pdf/wrong-positions.pdf",
        Damaged,
        ordinary.finish_with(|start| start + 7),
        "The table gives a slightly wrong position for every object.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "pdf/positions-past-end.pdf",
        Damaged,
        ordinary.finish_with(|_| 9_999_999_999),
        "The table places every object far past the end of the file.",
        ReadOrRefuse,
        PIECES,
    );
    let mut bytes = b"not part of the document\n".repeat(20);
    bytes.extend(&good);
    add(
        "pdf/junk-in-front.pdf",
        Damaged,
        bytes,
        "Half a kilobyte of other text in front of the PDF, which shifts every position.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "pdf/bad-compressed-data.pdf",
        Damaged,
        ordinary
            .clone()
            .with(4, stream("/Filter /FlateDecode", &[0xff; 200]))
            .finish(),
        "The page content is marked as compressed, but the data is not.",
        ReadOrRefuse,
        "A clean error, or a page without text that is reported as unreadable.",
    );
    let long = format!(
        "<< /Length 2147483647 >>\nstream\n{}\nendstream",
        show(ORDINARY)
    );
    add(
        "pdf/length-too-large.pdf",
        Misleading,
        ordinary.clone().with(4, long).finish(),
        "The page content claims to be 2 GB long.",
        ReadOrRefuse,
        "The claimed length is not reserved in memory. A clean error, or the page.",
    );
    let negative = format!("<< /Length -1 >>\nstream\n{}\nendstream", show(ORDINARY));
    add(
        "pdf/length-negative.pdf",
        Misleading,
        ordinary.clone().with(4, negative).finish(),
        "The page content claims a length of minus one.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "pdf/two-billion-pages.pdf",
        Misleading,
        ordinary
            .clone()
            .with(2, "<< /Type /Pages /Kids [3 0 R] /Count 2147483647 >>")
            .finish(),
        "Claims two billion pages and has one.",
        ReadOrRefuse,
        "The claimed number is not trusted: no memory is reserved for it and no loop runs that often. \
         A clean error, or the one page.",
    );
    add(
        "pdf/huge-page.pdf",
        Misleading,
        ordinary
            .clone()
            .with(
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2000000000 2000000000] /Contents 4 0 R \
                 /Resources << /Font << /F1 5 0 R >> >> >>",
            )
            .finish(),
        "One page that claims to be 700,000 km wide and high.",
        ReadOrRefuse,
        "No picture of that size is made. A clean error, or the text.",
    );
    let (mut bytes, _) = ordinary.body();
    let table = bytes.len();
    bytes.extend(b"6 0 obj\n");
    bytes.extend(stream(
        "/Type /XRef /Size 2147483647 /Index [0 2147483647] /W [1 2 1] /Root 1 0 R",
        &[0; 24],
    ));
    bytes.extend(format!("\nendobj\nstartxref\n{table}\n%%EOF\n").bytes());
    add(
        "pdf/two-billion-objects.pdf",
        Misleading,
        bytes,
        "The table of objects claims two billion entries and holds six.",
        ReadOrRefuse,
        "The claimed number is not trusted. A clean error, or the page.",
    );
    let mut locked = ordinary.clone();
    locked.trailer = format!(
        "/ID [<{0}> <{0}>] /Encrypt << /Filter /Standard /V 1 /R 2 /P -4 /O <{1}> /U <{1}> >>",
        "11".repeat(16),
        "22".repeat(32)
    );
    add(
        "pdf/unknown-password.pdf",
        Misleading,
        locked.finish(),
        "Says that it is protected by a password. The keys are made up, so no password opens it.",
        Refuse,
        "A clean error: password needed. No password is guessed beyond the empty one.",
    );

    add(
        "pdf/page-tree-circle.pdf",
        Reference,
        ordinary
            .clone()
            .with(2, "<< /Type /Pages /Kids [3 0 R 2 0 R] /Count 2 >>")
            .finish(),
        "The list of pages contains itself.",
        ReadOrRefuse,
        "The circle is noticed. A clean error, or the one real page.",
    );
    let mut circle = ordinary.clone();
    circle.trailer = "/Prev {table}".to_owned();
    add(
        "pdf/table-circle.pdf",
        Reference,
        circle.finish(),
        "The table of objects names itself as the table before it.",
        ReadOrRefuse,
        "The circle is noticed. A clean error, or the one page.",
    );
    add(
        "pdf/length-circle.pdf",
        Reference,
        ordinary
            .clone()
            .with(
                4,
                format!("<< /Length 4 0 R >>\nstream\n{}\nendstream", show(ORDINARY)),
            )
            .finish(),
        "To know the length of the page content, a reader must first read the page content.",
        ReadOrRefuse,
        PIECES,
    );
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 595 842] /Resources << /XObject << /X 6 0 R >> >>";
    add(
        "pdf/drawing-circle.pdf",
        Reference,
        ordinary
            .clone()
            .with(
                3,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R \
                 /Resources << /Font << /F1 5 0 R >> /XObject << /X 6 0 R >> >> >>",
            )
            .with(
                4,
                stream("", format!("{} /X Do", show(ORDINARY)).as_bytes()),
            )
            .with(6, stream(form, b"/X Do /X Do"))
            .finish(),
        "A drawing that contains itself twice, so that every level doubles the work.",
        ReadOrRefuse,
        "The circle is noticed, or a limit stops it. A clean error, or the text of the page.",
    );
    add(
        "pdf/actions.pdf",
        Reference,
        ordinary
            .clone()
            .with(
                1,
                "<< /Type /Catalog /Pages 2 0 R /OpenAction 6 0 R /AA << /WC 7 0 R >> >>",
            )
            .with(6, "<< /S /JavaScript /JS (var nearfold = 1;) >>")
            .with(7, "<< /S /URI /URI (http://nearfold.invalid/closed) >>")
            .finish(),
        "Asks to run a harmless line of JavaScript when opened, and to visit an address that cannot \
         exist when closed.",
        Read,
        "The text is read. Nothing is run and no address is contacted.",
    );

    let deep = 10_000;
    let mut nested = ordinary.clone();
    nested.trailer = format!("/Deep {}{}", "[".repeat(deep), "]".repeat(deep));
    add(
        "pdf/deep-lists.pdf",
        DeepNesting,
        nested.finish(),
        "10,000 lists inside each other, next to the table of objects.",
        ReadOrRefuse,
        "A depth limit stops it before the stack runs out. A clean error, or the page.",
    );
    let levels = 500;
    let mut tree = ordinary.clone();
    tree.set(2, "<< /Type /Pages /Kids [6 0 R] /Count 1 >>");
    for level in 0..levels {
        let number = 6 + level;
        let child = if level + 1 == levels { 3 } else { number + 1 };
        let parent = if level == 0 { 2 } else { number - 1 };
        tree.set(
            number,
            format!("<< /Type /Pages /Parent {parent} 0 R /Kids [{child} 0 R] /Count 1 >>"),
        );
    }
    add(
        "pdf/deep-page-tree.pdf",
        DeepNesting,
        tree.finish(),
        "The only page sits 500 levels down in the list of pages.",
        ReadOrRefuse,
        PIECES,
    );
    let saves = format!(
        "{}{} {}",
        "q ".repeat(deep),
        show(ORDINARY),
        "Q ".repeat(deep)
    );
    add(
        "pdf/deep-drawing-state.pdf",
        DeepNesting,
        ordinary
            .clone()
            .with(4, stream("", saves.as_bytes()))
            .finish(),
        "Saves the drawing state 10,000 times inside each other.",
        ReadOrRefuse,
        PIECES,
    );

    // White space is valid page content and costs a reader no more than its size.
    let spaces = || std::iter::repeat_n(vec![b' '; 1 << 20], 24);
    let text = show(ORDINARY).into_bytes();
    let once = packed(std::iter::once(text.clone()).chain(spaces()));
    let twice = packed([once.clone()]);
    let unpacked = (24 << 20) + text.len() as u64;
    add(
        "pdf/large-when-unpacked.pdf",
        DecompressionLimit,
        ordinary
            .clone()
            .with(4, stream("/Filter /FlateDecode", &once))
            .finish(),
        "One page whose content unpacks to 24 MB of spaces.",
        ReadOrRefuse,
        "Unpacking stops at the reader's limit. A clean error, or the text if the limit is higher.",
    );
    add(
        "pdf/packed-twice.pdf",
        DecompressionLimit,
        ordinary
            .with(4, stream("/Filter [/FlateDecode /FlateDecode]", &twice))
            .finish(),
        "The same 24 MB, compressed a second time.",
        ReadOrRefuse,
        "The limit counts what comes out of the last step. A clean error, or the text.",
    );
    let count = files.len();
    files[count - 2].unpacked_bytes = Some(unpacked);
    files[count - 1].unpacked_bytes = Some(unpacked + once.len() as u64);
}
