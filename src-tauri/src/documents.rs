//! Lets the core read documents through the worker program, which is a separate process. This file only
//! translates between the two; nothing in the app itself ever parses a document.

use nearfold_core::{ArchiveItem, DocumentReader, NOT_AVAILABLE, Passage, Place, PlaceKind};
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
            .map_err(code)
    }

    /// The worker is not kept in memory while there is nothing to read.
    fn rest(&self) {
        // Dropping the old one ends its process.
        *self.extractor() = new_extractor(&self.program);
    }

    fn lists(&self, name: &str) -> bool {
        kind_of(name) == Some(Kind::Zip)
    }

    /// Somebody is waiting for this, so it has a process of its own that is ended afterwards.
    fn list(
        &self,
        file: &File,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(ArchiveItem),
    ) -> Result<bool, &'static str> {
        let limits = Limits {
            time: Duration::from_secs(20),
            ..Limits::default()
        };
        Extractor::new(self.program.clone(), limits, None)
            .extract(file, Kind::Zip, cancel, |item| {
                if let Item::Entry(entry) = item {
                    sink(archive_item(entry));
                }
            })
            .map(|summary| !summary.truncated)
            .map_err(code)
    }
}

fn code(failure: Failure) -> &'static str {
    match failure {
        Failure::NotAvailable => NOT_AVAILABLE,
        other => other.code(),
    }
}

fn archive_item(entry: worker::ZipEntry) -> ArchiveItem {
    ArchiveItem {
        name: entry.name.0,
        folder: entry.folder,
        size: entry.size.try_into().unwrap_or(i64::MAX),
        modified: entry.modified.map(|time| {
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                time.year, time.month, time.day, time.hour, time.minute, time.second
            )
        }),
        nested: entry.nested,
        encrypted: entry.encrypted,
        link: entry.link,
        unsafe_name: entry.unsafe_name,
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
    use nearfold_core::{
        ArchivePage, Engine, FileRow, JobKind, JobState, Parts, ScanJob, SearchQuery, SystemFolders,
    };
    use nearfold_hostile_corpus::{Expected, Format, HostileFile};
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
        fs::write(files.join("tidy.ps1"), "# Tidy up\n$fruit = 'quince'\n").unwrap();
        let engine = open(temp.path());
        let job = scan(&engine, &files, JobKind::Texts);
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
                ("tidy.ps1".to_owned(), PlaceKind::Lines, Some(2)),
            ]
        );
        // A script can be searched, but not started.
        let script = SearchQuery {
            text: "tidy.ps1".into(),
            ..SearchQuery::default()
        };
        let script = engine.with(|index| index.search_files(&script)).unwrap();
        let script = engine.with(|index| index.get_file(script.items[0].id));
        assert!(!script.unwrap().openable);
    }

    /// An index with the real worker.
    fn open(temp: &Path) -> Engine {
        let test = std::env::current_exe().unwrap();
        // Cargo puts tests some folders below the programs.
        let reader = test
            .ancestors()
            .skip(1)
            .find_map(Worker::beside)
            .expect("build the worker programs first");
        let parts = Parts {
            reader: Some(reader),
            ..Parts::default()
        };
        Engine::open_with(&temp.join("data"), SystemFolders::default(), parts).unwrap()
    }

    /// Scans `files` and waits for the last job of that kind.
    fn scan(engine: &Engine, files: &Path, kind: JobKind) -> ScanJob {
        let root = engine.with(|index| index.add_root(files)).unwrap();
        engine.with(|index| index.start_scan(root.id)).unwrap();
        let start = Instant::now();
        loop {
            let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
            if let Some(job) = jobs.items.into_iter().find(|job| {
                job.kind == kind && !matches!(job.state, JobState::Queued | JobState::Running)
            }) {
                return job;
            }
            assert!(start.elapsed() < Duration::from_secs(300));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn indexed(engine: &Engine) -> Vec<FileRow> {
        let mut query = SearchQuery {
            limit: Some(500),
            ..SearchQuery::default()
        };
        let mut all = Vec::new();
        loop {
            let page = engine.with(|index| index.search_files(&query)).unwrap();
            all.extend(page.items);
            query.cursor = page.next_cursor;
            if query.cursor.is_none() {
                return all;
            }
        }
    }

    fn row<'a>(rows: &'a [FileRow], file: &HostileFile) -> &'a FileRow {
        let (folder, name) = file.path.split_once('/').unwrap();
        rows.iter()
            .find(|row| row.name == name && row.display_folder.ends_with(folder))
            .unwrap_or_else(|| panic!("{} is not in the index", file.path))
    }

    /// Every made-up document that is hard to read safely, through the whole app. None of them may stop the
    /// others, and what must be readable is stored.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn hostile_documents_do_not_stop_the_others() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        let files = nearfold_hostile_corpus::write_to(&folder).unwrap();
        let engine = open(temp.path());
        let job = scan(&engine, &folder, JobKind::Texts);
        assert_eq!(job.state, JobState::Completed);
        let rows = indexed(&engine);
        let mut read = 0;
        for file in &files {
            // An empty file has nothing to read, so it is not a problem either.
            if file.bytes.is_empty()
                || !matches!(kind_of(file.path), Some(kind) if kind != Kind::Zip)
            {
                continue;
            }
            let id = row(&rows, file).id;
            let details = engine.with(|index| index.get_file(id)).unwrap();
            let state = details
                .text
                .unwrap_or_else(|| panic!("{} was left out", file.path));
            match file.expected {
                Expected::Refuse => assert!(state.problem.is_some(), "{}", file.path),
                Expected::Read => assert_eq!(state.problem, None, "{}", file.path),
                Expected::ReadOrRefuse => {}
            }
            if file.expected == Expected::Read {
                let text = stored_text(&engine, id);
                for wanted in &file.text {
                    assert!(
                        text.contains(&packed(wanted)),
                        "{} lacks {wanted}",
                        file.path
                    );
                }
                read += 1;
            }
        }
        assert!(read > 25, "only {read} files must be readable");
        let query = SearchQuery {
            text: "\"Nearfold sample text\"".into(),
            limit: Some(500),
            ..SearchQuery::default()
        };
        let hits = engine.with(|index| index.search_contents(&query)).unwrap();
        for (path, kind) in [
            ("office/ordinary.docx", PlaceKind::Section),
            ("office/ordinary.xlsx", PlaceKind::Sheet),
            ("office/ordinary.pptx", PlaceKind::Slide),
        ] {
            let file = files.iter().find(|file| file.path == path).unwrap();
            let id = row(&rows, file).id;
            let hit = hits.items.iter().find(|hit| hit.file.id == id).unwrap();
            assert_eq!(
                (hit.place.kind, hit.place.number),
                (kind, Some(1)),
                "{path}"
            );
        }
    }

    /// Without the spaces, because a very long line is stored in pieces.
    fn packed(text: &str) -> String {
        text.split_whitespace().collect()
    }

    fn stored_text(engine: &Engine, id: i64) -> String {
        let (mut text, mut at) = (String::new(), None);
        loop {
            let page = engine
                .with(|index| index.read_text(id, "", at, false))
                .unwrap();
            for part in page.items.iter().flat_map(|item| &item.text) {
                text += &packed(&part.text);
            }
            match page.items.last() {
                Some(last) if page.has_later => at = Some(last.id + 1),
                _ => return text,
            }
        }
    }

    /// The same for archives, whose list is made when somebody asks for it.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn hostile_archives_are_listed_or_refused_and_nothing_is_unpacked() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        let files = nearfold_hostile_corpus::write_to(&folder).unwrap();
        let engine = open(temp.path());
        engine
            .with(|index| index.set_setting("search.contents", "off"))
            .unwrap();
        scan(&engine, &folder, JobKind::Scan);
        let rows = indexed(&engine);
        let before = all_paths(temp.path());
        let (mut listed, mut refused) = (0, 0);
        for file in &files {
            if kind_of(file.path) != Some(Kind::Zip) {
                continue;
            }
            let id = row(&rows, file).id;
            let top = engine.list_archive(id, "", None).unwrap();
            match (file.expected, &top.problem) {
                (Expected::Refuse, None) => panic!("{} was not refused", file.path),
                (Expected::Read, Some(problem)) => panic!("{}: {problem}", file.path),
                (_, Some(_)) => {
                    refused += 1;
                    assert!(top.items.is_empty() && top.files == 0);
                    continue;
                }
                _ => listed += 1,
            }
            for name in &file.text {
                assert!(has_name(&engine, id, name), "{} lacks {name}", file.path);
            }
            if !file.unsafe_names.is_empty() {
                assert!(
                    top.items
                        .iter()
                        .any(|item| item.note == Some("unsafe_name")),
                    "{} shows an unsafe name without a mark",
                    file.path
                );
            }
        }
        assert!(
            listed > 10 && refused > 3,
            "{listed} listed, {refused} refused"
        );
        assert_eq!(all_paths(temp.path()), before);
        for file in files.iter().filter(|file| file.format == Format::Zip) {
            assert!(fs::read(folder.join(file.path)).unwrap() == file.bytes);
        }
        // Anything else is not offered, whatever its contents are.
        let text = rows.iter().find(|row| row.name == "zip.txt").unwrap();
        assert!(engine.list_archive(text.id, "", None).is_err());
    }

    fn has_name(engine: &Engine, id: i64, name: &str) -> bool {
        let (folder, name) = name.rsplit_once('/').unwrap_or(("", name));
        let mut cursor = None;
        loop {
            let page: ArchivePage = engine.list_archive(id, folder, cursor.as_deref()).unwrap();
            if page.items.iter().any(|item| item.name == name) {
                return true;
            }
            cursor = page.next_cursor;
            if cursor.is_none() {
                return false;
            }
        }
    }

    fn all_paths(folder: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(all_paths(&path));
            }
            found.push(path);
        }
        found.sort();
        found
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
