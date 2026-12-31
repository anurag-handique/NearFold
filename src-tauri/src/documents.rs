//! Lets the core read documents through the worker program, which is a separate process. This file only
//! translates between the two; nothing in the app itself ever parses a document.

use nearfold_core::{DocumentReader, NOT_AVAILABLE, Passage, Place, PlaceKind};
use nearfold_extract_worker::protocol::{
    self as worker, Failure, Item, Kind, Limits, NoteKind, PdfLimits,
};
use nearfold_extract_worker::{Extractor, kind_of};
use std::env::consts::EXE_SUFFIX;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Raise it when the worker reads documents better, so that they are read again.
const VERSION: i64 = 1;

pub struct Worker {
    program: PathBuf,
    extractor: Mutex<Extractor>,
}

impl Worker {
    /// The programs are next to the app and never searched for anywhere else. Without both of them, the app
    /// offers nothing about document text.
    pub fn beside(app: &Path) -> Option<Arc<dyn DocumentReader>> {
        let program = |name: &str| app.with_file_name(format!("{name}{EXE_SUFFIX}"));
        let (reader, pdf) = (
            program("nearfold-extract-worker"),
            program("nearfold-extract-pdf"),
        );
        if !reader.is_file() || !pdf.is_file() {
            return None;
        }
        Some(Arc::new(Self {
            extractor: Mutex::new(new_extractor(&reader)),
            program: reader,
        }))
    }

    fn extractor(&self) -> MutexGuard<'_, Extractor> {
        self.extractor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Starts nothing yet. Scanned pages are not recognised: that needs Tesseract, which is not part of the app.
fn new_extractor(program: &Path) -> Extractor {
    Extractor::new(program.to_owned(), limits(), None)
}

/// Other work waits while one document is read, so a single one may not take an hour.
fn limits() -> Limits {
    Limits {
        // A little more than the core keeps, so that it notices when some is left out.
        output_bytes: 9 << 20,
        pdf: PdfLimits {
            total_time: Duration::from_secs(10 * 60),
            ..PdfLimits::default()
        },
        ..Limits::default()
    }
}

impl DocumentReader for Worker {
    fn version(&self) -> i64 {
        VERSION
    }

    /// The list of files in a ZIP is not text of a document.
    fn reads(&self, name: &str) -> bool {
        kind_of(name).is_some_and(|kind| kind != Kind::Zip)
    }

    fn read(
        &self,
        file: &File,
        name: &str,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> Result<bool, &'static str> {
        let kind = kind_of(name).ok_or(Failure::Unsupported.code())?;
        self.extractor()
            .extract(file, kind, cancel, |item| {
                if let Item::Text(part) = item {
                    sink(Passage {
                        place: place(part.place),
                        text: part.text,
                    });
                }
            })
            .map(|summary| !summary.truncated && summary.incomplete == 0)
            .map_err(|failure| match failure {
                Failure::NotAvailable => NOT_AVAILABLE,
                other => other.code(),
            })
    }

    /// The worker is not kept in memory while there is nothing to read.
    fn rest(&self) {
        // Dropping the old one ends its process.
        *self.extractor() = new_extractor(&self.program);
    }
}

fn place(from: worker::Place) -> Place {
    use worker::Place as From;
    let (kind, number, label, confidence) = match from {
        From::Lines { first, .. } => (PlaceKind::Lines, Some(first), None, None),
        From::Heading { heading, first, .. } => (PlaceKind::Lines, Some(first), heading, None),
        From::Row { row } => (PlaceKind::Row, Some(row), None, None),
        From::Section { heading, paragraph } => {
            (PlaceKind::Section, Some(paragraph), heading, None)
        }
        From::Note(kind) => {
            let label = match kind {
                NoteKind::Header => "Header",
                NoteKind::Footer => "Footer",
                NoteKind::Footnote => "Footnote",
                NoteKind::Endnote => "Endnote",
                NoteKind::Comment => "Comment",
                NoteKind::TextBox => "Text box",
            };
            let label = worker::Name(label.to_owned());
            (PlaceKind::Note, None, Some(label), None)
        }
        From::SheetRow { sheet, row } => (PlaceKind::Sheet, Some(row), Some(sheet), None),
        From::Slide {
            number,
            title,
            notes: false,
        } => (PlaceKind::Slide, Some(number), title, None),
        From::Slide { number, title, .. } => (PlaceKind::SlideNotes, Some(number), title, None),
        From::Page {
            number, confidence, ..
        } => (
            PlaceKind::Page,
            Some(u64::from(number)),
            None,
            confidence.map(f64::from),
        ),
    };
    Place {
        kind,
        number: number.and_then(|number| i64::try_from(number).ok()),
        label: label.map(|worker::Name(label)| label),
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nearfold_core::{Engine, JobKind, JobState, Parts, SearchQuery, SystemFolders};
    use std::fs;
    use std::time::Instant;

    #[test]
    fn without_its_programs_there_is_no_reader() {
        let empty = tempfile::tempdir().unwrap();
        assert!(Worker::beside(&empty.path().join("nearfold")).is_none());
    }

    #[test]
    fn places_keep_their_names_and_numbers() {
        let title = Some(worker::Name("Costs".into()));
        let slide = place(worker::Place::Slide {
            number: 4,
            title,
            notes: true,
        });
        assert_eq!(slide.kind, PlaceKind::SlideNotes);
        assert_eq!(
            (slide.number, slide.label.as_deref()),
            (Some(4), Some("Costs"))
        );
    }

    /// The whole way: a scan, the real worker, the index and a search. `npm run check` builds the programs
    /// first and runs this.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn real_documents_are_read_and_found() {
        let test = std::env::current_exe().unwrap();
        // Cargo puts tests some folders below the programs.
        let reader = test
            .ancestors()
            .skip(1)
            .find_map(Worker::beside)
            .expect("build the worker programs first");
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("files");
        fs::create_dir(&files).unwrap();
        fs::write(
            files.join("notes.md"),
            "# Garden\n\nPlant the quince in March.",
        )
        .unwrap();
        fs::write(files.join("plants.csv"), "name,price\nquince,12\npear,9\n").unwrap();
        fs::write(files.join("letter.pdf"), pdf("A quince pie for Sunday")).unwrap();
        fs::write(files.join("broken.docx"), "PK\x03\x04 quince").unwrap();
        fs::write(files.join("secret.env"), "quince=1").unwrap();
        let data = temp.path().join("data");
        let parts = Parts {
            reader: Some(reader),
            ..Parts::default()
        };
        let engine = Engine::open_with(&data, SystemFolders::default(), parts).unwrap();
        let root = engine.with(|index| index.add_root(&files)).unwrap();
        engine.with(|index| index.start_scan(root.id)).unwrap();
        let start = Instant::now();
        let job = loop {
            let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
            if let Some(job) = jobs.items.into_iter().find(|job| {
                job.kind == JobKind::Texts
                    && !matches!(job.state, JobState::Queued | JobState::Running)
            }) {
                break job;
            }
            assert!(start.elapsed() < Duration::from_secs(120));
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!((job.state, job.errors), (JobState::Completed, 1));
        let query = SearchQuery {
            text: "quince".into(),
            ..SearchQuery::default()
        };
        let page = engine.with(|index| index.search_contents(&query)).unwrap();
        let mut found: Vec<_> = page
            .items
            .into_iter()
            .map(|hit| (hit.file.name, hit.place.kind, hit.place.number))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            found,
            [
                ("letter.pdf".to_owned(), PlaceKind::Page, Some(1)),
                ("notes.md".to_owned(), PlaceKind::Lines, Some(3)),
                ("plants.csv".to_owned(), PlaceKind::Row, Some(2)),
            ]
        );
    }

    /// The smallest PDF with one line of text.
    fn pdf(text: &str) -> Vec<u8> {
        let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_owned(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_owned(),
        ];
        let mut file = "%PDF-1.4\n".to_owned();
        let mut places = Vec::new();
        for (at, object) in objects.iter().enumerate() {
            places.push(file.len());
            file += &format!("{} 0 obj\n{object}\nendobj\n", at + 1);
        }
        let table = file.len();
        file += "xref\n0 6\n0000000000 65535 f \n";
        for place in places {
            file += &format!("{place:010} 00000 n \n");
        }
        file += &format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
        file.into_bytes()
    }
}
