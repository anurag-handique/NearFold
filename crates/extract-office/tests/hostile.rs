//! Files made to exhaust, confuse or crash the readers.

mod common;

use common::*;
use nearfold_extract_office::{Kind, Limits, Reason, extract, list_zip};
use std::cell::Cell;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

fn refusal(bytes: &[u8], kind: Kind) -> Reason {
    read(bytes, kind).unwrap_err()
}

#[test]
fn entity_attacks_are_refused() {
    let bomb = r#"<!DOCTYPE d [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;">]>
        <w:document><w:body><w:p><w:r><w:t>&b;</w:t></w:r></w:p></w:body></w:document>"#;
    let outside = r#"<!DOCTYPE d [<!ENTITY x SYSTEM "file:///etc/passwd">]>
        <w:document><w:t>&x;</w:t></w:document>"#;
    for document in [bomb, outside] {
        let bytes = office("word/document.xml", document, &[]);
        assert_eq!(refusal(&bytes, Kind::Word), Reason::Hostile);
    }
    let undefined = word("<w:p><w:r><w:t>&nothing;</w:t></w:r></w:p>", &[]);
    assert_eq!(refusal(&undefined, Kind::Word), Reason::Damaged);
}

#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    let deep = word(&"<w:p>".repeat(1_000_000), &[]);
    assert_eq!(refusal(&deep, Kind::Word), Reason::Hostile);
}

#[test]
fn a_zip_bomb_is_stopped_early() {
    // 100 MB of blanks in about 100 KB.
    let bytes = word(&" ".repeat(100 << 20), &[]);
    assert!(bytes.len() < 1 << 20);
    let reason = refusal(&bytes, Kind::Word);
    assert!(
        matches!(reason, Reason::Damaged | Reason::SuspiciousCompression),
        "{reason}"
    );
    // The same, cut into short runs of text so that no single one is too long.
    let bytes = word(&format!("{}<w:p/>", " ".repeat(1 << 20)).repeat(100), &[]);
    assert_eq!(refusal(&bytes, Kind::Word), Reason::SuspiciousCompression);
}

#[test]
fn unpacked_size_is_counted_not_believed() {
    let bytes = word(
        "<w:p><w:r><w:t>a longer text than allowed</w:t></w:r></w:p>",
        &[],
    );
    let limits = Limits {
        unpacked_bytes: 200,
        ..Limits::default()
    };
    assert_eq!(
        read_with(&bytes, Kind::Word, &limits).unwrap_err(),
        Reason::TooLarge
    );
    let limits = Limits {
        office_file_bytes: 200,
        ..Limits::default()
    };
    assert_eq!(
        read_with(&bytes, Kind::Word, &limits).unwrap_err(),
        Reason::TooLarge
    );
}

/// A small file can point at one long text from millions of cells.
#[test]
fn repeated_shared_text_stops_at_the_limit() {
    let shared = format!("<sst><si><t>{}</t></si></sst>", "long text ".repeat(3000));
    let cells = r#"<c t="s"><v>0</v></c>"#.repeat(200);
    let rows = format!("<row>{cells}</row>").repeat(100);
    let bytes = excel(&rows, &[("xl/sharedStrings.xml", shared.as_bytes())]);
    let limits = Limits {
        output_bytes: 1 << 20,
        ..Limits::default()
    };
    let (parts, summary) = read_with(&bytes, Kind::Excel, &limits).unwrap();
    assert!(summary.truncated);
    assert!(parts.iter().map(|(_, text)| text.len()).sum::<usize>() <= 1 << 20);
}

/// Every sector of an old file names the next one, so a chain can be made to run in a circle.
#[test]
fn circles_in_old_files_end() {
    let folder = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    for (name, kind) in [
        ("libreoffice.doc", Kind::Word),
        ("libreoffice.xls", Kind::Excel),
        ("libreoffice.ppt", Kind::PowerPoint),
    ] {
        let whole = std::fs::read(format!("{folder}/{name}")).unwrap();
        let table = u32::from_le_bytes(whole[76..80].try_into().unwrap()) as usize;
        let table = (table + 1) * 512;
        for target in [0_u32, 1, 5, 0xffff_fffe] {
            let mut bytes = whole.clone();
            for entry in bytes[table..table + 512].as_chunks_mut::<4>().0 {
                entry.copy_from_slice(&target.to_le_bytes());
            }
            assert_ne!(read(&bytes, kind).err(), Some(Reason::Internal));
            // The list of table sectors itself.
            bytes[68..72].copy_from_slice(&target.to_le_bytes());
            assert_ne!(read(&bytes, kind).err(), Some(Reason::Internal));
        }
    }
}

#[test]
fn two_items_with_one_name_are_refused() {
    let text = "<w:document/>".as_bytes();
    let bytes = word("", &[("WORD/document.xml", text)]);
    assert_eq!(refusal(&bytes, Kind::Word), Reason::Hostile);
}

#[test]
fn time_and_cancelling_are_respected() {
    let word = word("<w:p><w:r><w:t>text</w:t></w:r></w:p>", &[]);
    let zip = zip(&[("a", b"a")]);
    let limits = Limits {
        time: Duration::ZERO,
        ..Limits::default()
    };
    for (bytes, kind) in [(&word[..], Kind::Word), (b"text", Kind::Text)] {
        assert_eq!(
            read_with(bytes, kind, &limits).unwrap_err(),
            Reason::TimedOut
        );
        let result = extract(
            Cursor::new(bytes),
            kind,
            &Limits::default(),
            &|| true,
            &mut |_| {},
        );
        assert_eq!(result.unwrap_err(), Reason::Cancelled);
    }
    assert_eq!(
        list_zip(Cursor::new(&zip), &limits, &|| false).unwrap_err(),
        Reason::TimedOut
    );

    // In the middle of a file, not only before it.
    let seen = Cell::new(0);
    let long = "one line of text\n".repeat(10_000);
    let result = extract(
        Cursor::new(long),
        Kind::Text,
        &Limits::default(),
        &|| seen.get() >= 3,
        &mut |_| seen.set(seen.get() + 1),
    );
    assert_eq!((result.unwrap_err(), seen.get()), (Reason::Cancelled, 3));
}

/// Fails like a drive that is unplugged after `left` bytes.
struct Unplugged {
    inner: Cursor<Vec<u8>>,
    left: usize,
}

impl Read for Unplugged {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let size = out.len().min(self.left);
        if size == 0 {
            return Err(io::Error::other("device not ready"));
        }
        let count = self.inner.read(&mut out[..size])?;
        self.left -= count;
        Ok(count)
    }
}

impl Seek for Unplugged {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

#[test]
fn a_drive_error_is_not_called_damage() {
    let bytes = word("<w:p><w:r><w:t>text</w:t></w:r></w:p>", &[]);
    for left in [0, 100, bytes.len()] {
        let input = Unplugged {
            inner: Cursor::new(bytes.clone()),
            left,
        };
        let result = extract(
            input,
            Kind::Word,
            &Limits::default(),
            &|| false,
            &mut |_| {},
        );
        if left < bytes.len() {
            assert_eq!(result.unwrap_err(), Reason::Unreadable, "{left}");
        }
    }
}

/// A bug anywhere below must cost one file only.
#[test]
fn a_panic_becomes_an_error() {
    let result = extract(
        Cursor::new("text"),
        Kind::Text,
        &Limits::default(),
        &|| false,
        &mut |_| panic!("made up for this test"),
    );
    assert_eq!(result.unwrap_err(), Reason::Internal);
}

/// Real files with random damage. Any answer is fine except a panic, a hang or too much text.
#[test]
fn damaged_files_never_crash() {
    let folder = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let limits = Limits {
        time: Duration::from_secs(10),
        ..Limits::default()
    };
    let rounds = std::env::var("ROUNDS").map_or(50, |rounds| rounds.parse().unwrap());
    let mut samples: Vec<(Vec<u8>, Kind)> = vec![
        ("a,\"b\nc\"\n\"d\",e\n".repeat(20).into(), Kind::Csv),
        (
            "# a\n```\nb\n```\nc\n===\n".repeat(20).into(),
            Kind::Markdown,
        ),
    ];
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if let Some(kind) = Kind::from_name(name).filter(|&kind| kind != Kind::Code) {
            let packed = std::fs::read(&path).unwrap();
            // Damage inside packed data is mostly caught while unpacking, so also damage the XML.
            if packed.starts_with(b"PK") {
                samples.push((stored(&packed), kind));
            }
            samples.push((packed, kind));
        }
    }
    assert_eq!(samples.len(), 17);
    for (sample, kind) in &samples {
        for _ in 0..rounds {
            let mut bytes = sample.clone();
            for _ in 0..=random(8) {
                let at = random(bytes.len());
                match random(4) {
                    0 => bytes[at] = random(256) as u8,
                    1 => bytes[at] ^= 1 << random(8),
                    2 => bytes[at] = b"<>&\"/\0\n#"[random(8)],
                    _ if random(8) == 0 => bytes.truncate(at.max(1)),
                    _ => {
                        let end = (at + random(40)).min(bytes.len());
                        bytes.copy_within(at..end, random(at + 1));
                    }
                }
            }
            let started = Instant::now();
            if let Err(reason) = read_with(&bytes, *kind, &limits) {
                assert!(
                    !matches!(reason, Reason::Internal | Reason::TimedOut),
                    "{reason}"
                );
            }
            let listed = list_zip(Cursor::new(&bytes), &limits, &|| false);
            assert_ne!(listed.err(), Some(Reason::Internal));
            assert!(started.elapsed() < Duration::from_secs(10));
        }
    }
}

/// The same archive without compression, and without checksums that would stop every change early.
fn stored(packed: &[u8]) -> Vec<u8> {
    let mut from = zip::ZipArchive::new(Cursor::new(packed)).unwrap();
    let mut to = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..from.len() {
        let mut file = from.by_index(index).unwrap();
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        to.start_file(file.name().unwrap().into_owned(), options)
            .unwrap();
        io::copy(&mut file, &mut to).unwrap();
    }
    to.finish().unwrap().into_inner()
}
