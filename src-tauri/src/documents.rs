//! Lets the core read documents through the worker program, which is a separate process. This file only
//! translates between the two; nothing in the app itself ever parses a document.

use neofile_core::{
    ArchiveItem, CANCELLED, DocumentReader, NOT_AVAILABLE, Passage, Place, PlaceKind, TablePart,
    Unpacked,
};
use neofile_extract_pdf as pdf;
use neofile_extract_worker::protocol::{
    self as worker, Failure, Item, Kind, Limits, NoteKind, Ocr, PdfLimits, Task,
};
use neofile_extract_worker::{Extractor, archive_kind, kind_of};
use neofile_tables::{Doubt, Place as TablePlace, Table};
use std::env::consts::EXE_SUFFIX;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Raise it when the worker reads documents better, so that they are read again.
const VERSION: i64 = 1;
/// The same for sound and video, which take no time to read again. Version 1 named MP3 twice.
const MEDIA_VERSION: i64 = 2;
/// And for ZIP files. Version 1 left out the PDFs in them.
const ZIP_VERSION: i64 = 3;
/// And for tables. Version 1 left empty cells out, so that it was not known which column a value is in.
const TABLE_VERSION: i64 = 2;

pub struct Worker {
    program: PathBuf,
    /// Reads scanned pages. The languages are filled in for each document.
    scans: Option<Ocr>,
    current: Mutex<Current>,
}

/// A worker process is set up once, so other languages or limits need another one.
struct Current {
    languages: Vec<String>,
    memory: Option<u64>,
    extractor: Extractor,
}

impl Worker {
    /// The programs are next to the app and never searched for anywhere else. Without both of them, the app
    /// offers nothing about document text. Without the third, Tesseract, and its language data next to the app
    /// or in `resources`, it does not offer to read scanned pages. `temporary` is a private folder for pages
    /// that are being read; what is in it is deleted after each document.
    pub fn beside(
        app: &Path,
        resources: Option<&Path>,
        temporary: PathBuf,
    ) -> Option<Arc<dyn DocumentReader>> {
        let program = |name: &str| app.with_file_name(format!("{name}{EXE_SUFFIX}"));
        let (reader, pdf) = (
            program("neofile-extract-worker"),
            program("neofile-extract-pdf"),
        );
        if !reader.is_file() || !pdf.is_file() {
            return None;
        }
        let tesseract = program("neofile-tesseract");
        let data = [app.parent(), resources]
            .into_iter()
            .flatten()
            .map(|folder| folder.join("tessdata"))
            .find(|data| LANGUAGES.iter().all(|name| data.join(name).is_file()));
        let scans = data.filter(|_| tesseract.is_file()).map(|data| Ocr {
            program: tesseract,
            data,
            temporary,
            languages: Vec::new(),
        });
        let extractor = Extractor::new(reader.clone(), limits(None), None);
        Some(Arc::new(Self {
            program: reader,
            scans,
            current: Mutex::new(Current {
                languages: Vec::new(),
                memory: None,
                extractor,
            }),
        }))
    }

    fn current(&self) -> MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts nothing yet.
    fn new_extractor(&self, languages: &[String], memory: Option<u64>) -> Extractor {
        let ocr = self.scans.as_ref().filter(|_| !languages.is_empty());
        let ocr = ocr.map(|scans| Ocr {
            languages: languages.to_vec(),
            ..scans.clone()
        });
        Extractor::new(self.program.clone(), limits(memory), ocr)
    }
}

/// Everything that the choices in Settings need. The last one finds out which way up a page is.
const LANGUAGES: [&str; 3] = ["eng.traineddata", "hin.traineddata", "osd.traineddata"];

/// Other work waits while one document is read, so a single one may not take an hour. A clean scanned page
/// takes a second or two, and what was read in this time is kept.
///
/// `memory` can only lower what each program may use.
fn limits(memory: Option<u64>) -> Limits {
    let most = |usual: u64| memory.map_or(usual, |memory| memory.min(usual));
    let small = |usual: usize| usize::try_from(most(usual as u64)).unwrap_or(usual);
    let usual = Limits::default();
    Limits {
        memory_bytes: small(usual.memory_bytes),
        // A little more than the core keeps, so that it notices when some is left out.
        output_bytes: 9 << 20,
        pdf: PdfLimits {
            total_time: Duration::from_secs(20 * 60),
            memory_bytes: small(usual.pdf.memory_bytes),
            ocr_memory_bytes: most(usual.pdf.ocr_memory_bytes),
            ..usual.pdf
        },
        ..usual
    }
}

impl DocumentReader for Worker {
    fn version(&self, name: &str) -> i64 {
        match kind_of(name) {
            Some(Kind::Media) => MEDIA_VERSION,
            Some(Kind::Zip) => ZIP_VERSION,
            Some(Kind::Excel | Kind::Csv) => TABLE_VERSION,
            _ => VERSION,
        }
    }

    fn reads(&self, name: &str) -> bool {
        kind_of(name).is_some_and(|kind| kind != Kind::Picture)
    }

    fn reads_scans(&self) -> bool {
        self.scans.is_some()
    }

    fn reads_picture(&self, name: &str) -> bool {
        self.reads_scans() && kind_of(name) == Some(Kind::Picture)
    }

    fn read(
        &self,
        file: &File,
        name: &str,
        languages: &[String],
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Passage),
    ) -> Result<bool, &'static str> {
        let kind = kind_of(name).ok_or(Failure::Unsupported.code())?;
        let mut current = self.current();
        if current.languages != languages {
            // Dropping the old one ends its process.
            current.extractor = self.new_extractor(languages, current.memory);
            current.languages = languages.to_vec();
        }
        let mut pages = false;
        let mut inside = None;
        // For a ZIP, the documents in it.
        let task = match kind {
            Kind::Zip => Task::ZipDocuments,
            kind => Task::Read(kind),
        };
        current
            .extractor
            .run(file, &task, cancel, |item| {
                if let Item::Inside(name) = &item {
                    inside = Some(name.0.clone());
                }
                if let Item::Media(media) = &item {
                    sink(description(media));
                }
                if let Item::Text(part) = item {
                    pages |= !part.text.is_empty();
                    let mut place = place(part.place);
                    // A photo has no pages.
                    if kind == Kind::Picture {
                        place.number = None;
                    }
                    place.inside.clone_from(&inside);
                    sink(Passage {
                        place,
                        text: part.text,
                    });
                }
            })
            .map(|summary| !summary.truncated && summary.incomplete == 0)
            .or_else(|failure| match failure {
                // Hundreds of scanned pages can take longer. The ones that were read are good.
                Failure::TimedOut if kind == Kind::Pdf && pages => Ok(false),
                other => Err(code(other)),
            })
    }

    fn limit_memory(&self, bytes: Option<u64>) {
        let mut current = self.current();
        if current.memory != bytes {
            current.extractor = self.new_extractor(&current.languages, bytes);
            current.memory = bytes;
        }
    }

    /// The worker is not kept in memory while there is nothing to read.
    fn rest(&self) {
        let mut current = self.current();
        current.extractor = self.new_extractor(&current.languages, current.memory);
    }

    fn lists(&self, name: &str) -> bool {
        archive_kind(name).is_some()
    }

    fn unpacks(&self, name: &str) -> bool {
        archive_kind(name) == Some(Kind::Zip)
    }

    /// Somebody is waiting for this, so it has a process of its own that is ended afterwards.
    fn list(
        &self,
        name: &str,
        file: &File,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(ArchiveItem),
    ) -> Result<bool, &'static str> {
        let kind = archive_kind(name).ok_or(Failure::Unsupported.code())?;
        let limits = Limits {
            time: Duration::from_secs(20),
            ..Limits::default()
        };
        Extractor::new(self.program.clone(), limits, None)
            .extract(file, kind, cancel, |item| {
                if let Item::Entry(entry) = item {
                    sink(archive_item(entry));
                }
            })
            .map(|summary| !summary.truncated)
            .map_err(code)
    }

    fn unpack(
        &self,
        file: &File,
        numbers: &[usize],
        bytes: u64,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(Unpacked),
    ) -> Result<(), &'static str> {
        let task = Task::ZipItems {
            numbers: numbers.to_vec(),
            bytes,
        };
        Extractor::new(self.program.clone(), Limits::default(), None)
            .run(file, &task, cancel, |item| match item {
                Item::Bytes { number, bytes } => sink(Unpacked::Bytes(number, bytes.0)),
                Item::ItemEnd { number, failure } => {
                    sink(Unpacked::End(number, failure.is_none()));
                }
                _ => {}
            })
            .map(|_| ())
            .map_err(code)
    }

    fn has_picture(&self, name: &str) -> bool {
        matches!(kind_of(name), Some(Kind::Picture | Kind::Pdf))
    }

    /// In a process of its own, which ends afterwards. What it gives back is a picture that it drew itself.
    fn picture(&self, file: &File, name: &str, side: u32) -> Result<Option<Vec<u8>>, &'static str> {
        let options = pdf::Options {
            picture: kind_of(name) == Some(Kind::Picture),
            small_picture: Some(side),
            limits: pdf::Limits {
                file_bytes: 128 << 20,
                memory_bytes: 768 << 20,
                page_time: Duration::from_secs(10),
                ocr_time: Duration::from_secs(5),
                total_time: Duration::from_secs(10),
                ..pdf::Limits::default()
            },
            ..pdf::Options::default()
        };
        let program = self
            .program
            .with_file_name(format!("neofile-extract-pdf{EXE_SUFFIX}"));
        let mut small = None;
        pdf::extract(&program, file, &options, &AtomicBool::new(false), |page| {
            small = page.small;
        })
        .map_err(|_| Failure::Unsupported.code())?;
        // JPEG, whatever the worker said.
        Ok(small.filter(|bytes| bytes.starts_with(&[0xff, 0xd8, 0xff])))
    }

    fn is_recording(&self, name: &str) -> bool {
        kind_of(name) == Some(Kind::Media)
    }

    fn has_tables(&self, name: &str) -> bool {
        // The older formats have no reader for tables.
        let old = |ending: &str| {
            ["doc", "dot", "xls", "xlt"]
                .iter()
                .any(|old| ending.eq_ignore_ascii_case(old))
        };
        matches!(
            kind_of(name),
            Some(Kind::Word | Kind::Excel | Kind::Csv | Kind::Pdf)
        ) && name
            .rsplit_once('.')
            .is_some_and(|(_, ending)| !old(ending))
    }

    /// Like `list`, in a process of its own.
    fn tables(
        &self,
        file: &File,
        name: &str,
        cancel: &AtomicBool,
        sink: &mut dyn FnMut(TablePart),
    ) -> Result<bool, &'static str> {
        let kind = kind_of(name).ok_or(Failure::Unsupported.code())?;
        let usual = Limits::default();
        let limits = Limits {
            // Somebody is waiting. What was found until then is shown.
            pdf: PdfLimits {
                total_time: Duration::from_secs(120),
                ..usual.pdf
            },
            ..usual
        };
        Extractor::new(self.program.clone(), limits, None)
            .run(file, &Task::Tables(kind), cancel, |item| match item {
                Item::Table(table) => sink(TablePart::Start(empty_table(table))),
                Item::Rows(rows) => sink(TablePart::Rows(rows.0)),
                _ => {}
            })
            .map(|summary| !summary.truncated && summary.incomplete == 0)
            .map_err(code)
    }
}

fn empty_table(from: worker::Table) -> Table {
    use worker::TablePlace as From;
    Table {
        place: match from.place {
            From::Rows { first, last } => TablePlace::Rows { first, last },
            From::Sheet { sheet, range, name } => TablePlace::Sheet {
                sheet: sheet.0,
                range,
                name: name.map(|name| name.0),
            },
            From::Document {
                number,
                paragraph,
                after,
            } => TablePlace::Document {
                number,
                paragraph,
                after: after.map(|name| name.0),
            },
            From::Page { page, number } => TablePlace::Page { page, number },
        },
        columns: from.columns,
        rows: Vec::new(),
        merged: from.merged,
        nested: from.nested,
        uncalculated: from.uncalculated,
        truncated: from.truncated,
        doubt: from.doubt.map(|doubt| match doubt {
            worker::TableDoubt::Gaps => Doubt::Gaps,
            worker::TableDoubt::Uneven => Doubt::Uneven,
            worker::TableDoubt::Letters => Doubt::Letters,
        }),
    }
}

fn code(failure: Failure) -> &'static str {
    match failure {
        Failure::NotAvailable => NOT_AVAILABLE,
        Failure::Cancelled => CANCELLED,
        other => other.code(),
    }
}

/// What a sound or video file says about itself, as text, so that it is found like any other text.
fn description(media: &worker::Media) -> Passage {
    let mut lines = Vec::new();
    for (what, name) in [
        ("Title", &media.title),
        ("Artist", &media.artist),
        ("Album", &media.album),
        ("Album artist", &media.album_artist),
        ("Track", &media.track),
        ("Genre", &media.genre),
        ("Date", &media.date),
    ] {
        lines.extend(name.as_ref().map(|name| format!("{what}: {}", name.0)));
    }
    if let Some(duration) = media.duration {
        // Rounded, as players show it.
        let seconds = duration.as_secs() + u64::from(duration.subsec_millis() >= 500);
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let about = if media.duration_estimated {
            "about "
        } else {
            ""
        };
        lines.push(if hours > 0 {
            format!("Length: {about}{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("Length: {about}{minutes}:{seconds:02}")
        });
    }
    let mut format = vec![media.format.clone()];
    if let Some(video) = media.video.first() {
        format.extend(video.codec.clone());
        format.extend(
            video
                .resolution
                .map(|(width, height)| format!("{width} × {height}")),
        );
    }
    if let Some(audio) = media.audio.first() {
        // For MP3 and FLAC, the file and the sound in it have the same name.
        format.extend(audio.codec.clone().filter(|codec| *codec != media.format));
        format.extend(audio.channels.map(|channels| match channels {
            1 => "mono".to_owned(),
            2 => "stereo".to_owned(),
            more => format!("{more} channels"),
        }));
        format.extend(
            audio
                .sample_rate
                .map(|rate| format!("{} kHz", f64::from(rate / 100) / 10.0)),
        );
    }
    lines.push(format!("Format: {}", format.join(", ")));
    let label = if media.video.is_empty() {
        "About this recording"
    } else {
        "About this video"
    };
    Passage {
        place: Place {
            kind: PlaceKind::Note,
            number: None,
            label: Some(label.to_owned()),
            confidence: None,
            inside: None,
        },
        text: lines.join("\n"),
    }
}

fn archive_item(entry: worker::ZipEntry) -> ArchiveItem {
    ArchiveItem {
        name: entry.name.0,
        folder: entry.folder,
        size: entry.size.try_into().unwrap_or(i64::MAX),
        modified: entry.modified.map(|time| {
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}",
                time.year,
                time.month,
                time.day,
                time.hour,
                time.minute,
                time.second,
                if entry.utc { "Z" } else { "" }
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
        inside: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neofile_core::{
        ArchivePage, Engine, FileRow, JobKind, JobState, Parts, ScanJob, SearchQuery, SystemFolders,
    };
    use neofile_hostile_corpus::{Expected, Format, HostileFile};
    use std::fs;
    use std::time::Instant;

    #[test]
    fn without_its_programs_there_is_no_reader() {
        let empty = tempfile::tempdir().unwrap();
        assert!(Worker::beside(&empty.path().join("neofile"), None, PathBuf::new()).is_none());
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
            .find_map(|app| Worker::beside(app, None, temp.join("pages")))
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
        let files = neofile_hostile_corpus::write_to(&folder).unwrap();
        let engine = open(temp.path());
        let job = scan(&engine, &folder, JobKind::Texts);
        assert_eq!(job.state, JobState::Completed);
        let rows = indexed(&engine);
        let mut read = 0;
        for file in &files {
            // An empty file has nothing to read, so it is not a problem either.
            if file.bytes.is_empty()
                || !kind_of(file.path)
                    .is_some_and(|kind| !matches!(kind, Kind::Zip | Kind::Picture))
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
            text: "\"Neofile sample text\"".into(),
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
        let files = neofile_hostile_corpus::write_to(&folder).unwrap();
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
            // The history of space is written a moment after a scan, with SQLite's own short-lived file.
            let name = path.file_name().unwrap().to_string_lossy();
            if !name.starts_with("history.db") && !name.ends_with("-journal") {
                found.push(path);
            }
        }
        found.sort();
        found
    }

    fn id_of(engine: &Engine, name: &str) -> i64 {
        let rows = indexed(engine);
        rows.iter().find(|row| row.name == name).unwrap().id
    }

    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn small_pictures_of_real_files() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/extract-pdf/tests/fixtures/"
        );
        for name in ["tables.pdf", "screen.png", "password.pdf"] {
            fs::copy(Path::new(fixtures).join(name), folder.join(name)).unwrap();
        }
        fs::write(folder.join("broken.jpg"), "no picture").unwrap();
        fs::write(folder.join("notes.txt"), "text").unwrap();
        let engine = open(temp.path());
        scan(&engine, &folder, JobKind::Scan);
        let picture = |name: &str| engine.small_picture(id_of(&engine, name), 256).unwrap();
        for name in ["tables.pdf", "screen.png"] {
            let bytes = picture(name).unwrap();
            assert!(bytes.starts_with(&[0xff, 0xd8]) && bytes.len() < 100_000);
        }
        for name in ["password.pdf", "broken.jpg", "notes.txt"] {
            assert_eq!(picture(name), None, "{name}");
        }
    }

    /// A RAR is listed when somebody asks. Its text is never read, and nothing can be taken out of it.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn a_rar_is_only_listed() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        let real = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/extract-office/tests/fixtures/rar/"
        );
        for name in ["rar5-subdirs.rar", "rar5-hpsw.rar"] {
            fs::copy(Path::new(real).join(name), folder.join(name)).unwrap();
        }
        let engine = open(temp.path());
        scan(&engine, &folder, JobKind::Scan);
        let id = id_of(&engine, "rar5-subdirs.rar");
        let page = engine.list_archive(id, "sub/with space", None).unwrap();
        assert_eq!(page.problem, None);
        assert_eq!(page.items[0].name, "long fn.txt");
        let modified = page.items[0].modified.as_deref();
        assert_eq!(modified, Some("2020-07-20T18:02:17Z"));
        assert!(engine.plan_extract(id, &[], temp.path()).is_err());
        let locked = id_of(&engine, "rar5-hpsw.rar");
        let page = engine.list_archive(locked, "", None).unwrap();
        assert_eq!(page.problem.as_deref(), Some("password_protected"));
    }

    /// Documents inside a ZIP are found, except where a skip rule says otherwise.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn documents_in_real_zips_are_found_and_skip_rules_hold() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        let mut zip = zip::ZipWriter::new(File::create(folder.join("old.zip")).unwrap());
        for (name, text) in [
            ("2024/pie.txt", "One\nA quince pie"),
            ("node_modules/x.txt", "quince"),
            ("private/y.txt", "quince"),
            ("keys/.env", "quince"),
        ] {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name, options).unwrap();
            std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        let options = zip::write::SimpleFileOptions::default();
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/extract-pdf/tests/fixtures/"
        );
        for (name, from) in [
            ("2023/prices.pdf", "tables.pdf"),
            ("private/prices.pdf", "tables.pdf"),
            ("locked.pdf", "password.pdf"),
            ("scan.pdf", "scan.pdf"),
        ] {
            zip.start_file(name, options).unwrap();
            let bytes = fs::read(Path::new(fixtures).join(from)).unwrap();
            std::io::Write::write_all(&mut zip, &bytes).unwrap();
        }
        zip.start_file("broken.pdf", options).unwrap();
        std::io::Write::write_all(&mut zip, b"%PDF-1.7 and no more").unwrap();
        zip.finish().unwrap();
        let engine = open(temp.path());
        engine
            .with(|index| {
                index.add_exclusion(None, neofile_core::ExclusionKind::DirName, "private")
            })
            .unwrap();
        assert_eq!(scan(&engine, &folder, JobKind::Texts).errors, 0);
        let query = SearchQuery {
            text: "quince".into(),
            ..SearchQuery::default()
        };
        let page = engine.with(|index| index.search_contents(&query)).unwrap();
        let [hit] = &page.items[..] else {
            panic!("{:?}", page.items);
        };
        assert_eq!(hit.file.name, "old.zip");
        assert_eq!(hit.place.inside.as_deref(), Some("2024/pie.txt"));
        assert_eq!(hit.place.number, Some(2));
        // A PDF in it is found by its page. The bad ones beside it cost nothing else.
        let query = SearchQuery {
            text: "worn near the cleats".into(),
            ..SearchQuery::default()
        };
        let page = engine.with(|index| index.search_contents(&query)).unwrap();
        let [hit] = &page.items[..] else {
            panic!("{:?}", page.items);
        };
        assert_eq!(hit.place.inside.as_deref(), Some("2023/prices.pdf"));
        assert_eq!(
            (hit.place.kind, hit.place.number),
            (PlaceKind::Page, Some(4))
        );
    }

    /// Names, dates, reminders and checks from text the real worker read.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn facts_are_found_with_their_lines_and_reminders_are_kept() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join("rental agreement.txt"),
            "Rental agreement\nTenant: Asha Rao\nOwner: Northwind Traders Pvt. Ltd.\n\
             Signed on 2 January 2026\nRent ₹25,000 due on 5 March 2099\nValid until 03/04/2099\n",
        )
        .unwrap();
        let engine = open(temp.path());
        scan(&engine, &folder, JobKind::Texts);
        let id = id_of(&engine, "rental agreement.txt");

        let organisations = engine.knowledge_entities("organisation").unwrap();
        assert_eq!(organisations.items.len(), 1, "{organisations:?}");
        let named = engine
            .knowledge_entity("organisation", &organisations.items[0].key)
            .unwrap();
        assert!(named[0].line.contains("Northwind"));
        let middle = neofile_core::GraphPoint::Name {
            of: "organisation".into(),
            key: organisations.items[0].key.clone(),
        };
        let graph = engine.knowledge_graph(&middle).unwrap();
        assert_eq!(graph.nodes[0].step, 0);
        assert_eq!(
            (graph.nodes[1].label.as_str(), graph.nodes[1].step),
            ("rental agreement.txt", 1)
        );
        assert!(graph.nodes[2..].iter().all(|node| node.step == 2) && graph.nodes.len() > 3);
        let why = graph.edges[0].evidence.as_ref().unwrap();
        assert!(why.line.contains("Northwind"));
        for edge in &graph.edges {
            assert!(edge.evidence.is_some() && edge.one < graph.nodes.len());
        }
        let gone = neofile_core::GraphPoint::File { file_id: 999_999 };
        assert!(engine.knowledge_graph(&gone).unwrap().nodes.is_empty());
        let timeline = engine.knowledge_timeline(false).unwrap();
        assert!(timeline.events.iter().any(|one| one.day == "2026-01-02"));
        let unclear = &timeline.open[0];
        assert_eq!(unclear.readings.len(), 2);
        // The person says which it is, and can take that back.
        engine
            .correct_date(id, &unclear.key, Some("2099-04-03"), false)
            .unwrap();
        assert!(engine.knowledge_timeline(false).unwrap().open.is_empty());

        let deadlines = engine.knowledge_deadlines().unwrap();
        assert!(deadlines.due.is_empty());
        let due = deadlines
            .upcoming
            .iter()
            .find(|one| one.day.as_deref() == Some("2099-03-05"))
            .unwrap();
        assert_eq!(due.days_before, None);
        engine.set_reminder(id, &due.key, Some(u16::MAX)).unwrap();
        let deadlines = engine.knowledge_deadlines().unwrap();
        assert!(
            deadlines
                .upcoming
                .iter()
                .any(|one| one.days_before.is_some())
        );
        engine.set_reminder(id, &due.key, None).unwrap();

        let item = |words: &str| neofile_core::CheckItem {
            words: vec![words.into()],
            count: 1,
            most_months: None,
            must_be_valid: false,
        };
        let checked = engine
            .check_documents(&[item("rental agreement"), item("passport")])
            .unwrap();
        assert_eq!((checked[0].state, checked[1].state), ("present", "missing"));

        let facts = engine.file_facts(id).unwrap();
        assert!(!facts.dates.is_empty() && !facts.amounts.is_empty());
        assert!(facts.amounts[0].readings[0].starts_with('₹'));
    }

    /// Extracting through the real worker, into a new folder that nothing is replaced in.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn real_zips_are_extracted_after_a_plan() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        let big = "words ".repeat(100_000);
        let mut zip = zip::ZipWriter::new(File::create(folder.join("old.zip")).unwrap());
        for (name, text) in [
            ("2024/a.txt", big.as_str()),
            ("2024/empty.txt", ""),
            ("b.txt", "bee"),
            ("../escape.txt", "no"),
        ] {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name, options).unwrap();
            std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let engine = open(temp.path());
        scan(&engine, &folder, JobKind::Scan);
        let id = id_of(&engine, "old.zip");
        let into = temp.path().join("out");
        fs::create_dir(&into).unwrap();

        // Nothing is written by planning.
        let plan = engine.plan_extract(id, &[], &into).unwrap();
        assert_eq!((plan.files, plan.skipped_count), (3, 1));
        assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
        assert!(engine.approve_extract(plan.id + 1).is_err());
        let report = engine.approve_extract(plan.id).unwrap();
        assert_eq!(
            (report.files, report.failed_count, report.stopped),
            (3, 1, None)
        );
        assert_eq!(
            fs::read_to_string(into.join("old/2024/a.txt")).unwrap(),
            big
        );
        assert_eq!(fs::read_to_string(into.join("old/b.txt")).unwrap(), "bee");
        assert!(!into.join("escape.txt").exists() && !temp.path().join("escape.txt").exists());
        // Once only, and again only into another folder.
        assert!(engine.approve_extract(plan.id).is_err());
        let again = engine.plan_extract(id, &["2024".into()], &into).unwrap();
        assert!(again.folder.ends_with("old (2)"));
        assert_eq!(engine.approve_extract(again.id).unwrap().files, 2);
        assert!(!into.join("old (2)/b.txt").exists());
        // Never into Neofile's own folder.
        assert!(
            engine
                .plan_extract(id, &[], &temp.path().join("data"))
                .is_err()
        );
    }

    /// Tables through the real worker, to a CSV file.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn real_tables_are_shown_and_saved() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("costs.csv"), "Region,Sum\n=1+1,\"4,12,000\"\n").unwrap();
        let sheet = neofile_hostile_corpus::all()
            .into_iter()
            .find(|file| file.path == "office/ordinary.xlsx")
            .unwrap();
        fs::write(folder.join("sheet.xlsx"), sheet.bytes).unwrap();
        let pdf = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/extract-pdf/tests/fixtures/tables.pdf"
        );
        fs::copy(pdf, folder.join("price list.pdf")).unwrap();
        fs::write(folder.join("broken.docx"), "PK\x03\x04").unwrap();
        fs::write(folder.join("notes.txt"), "a,b").unwrap();
        let engine = open(temp.path());
        scan(&engine, &folder, JobKind::Texts);
        let id = id_of(&engine, "costs.csv");
        assert!(engine.with(|index| index.get_file(id)).unwrap().tables);
        let list = engine.list_tables(id).unwrap();
        assert_eq!(
            (list.problem, list.complete, list.tables.len()),
            (None, true, 1)
        );
        let table = &list.tables[0];
        assert_eq!((table.rows, table.columns), (2, 2));
        assert_eq!(table.place, "Rows 1 to 2");
        assert_eq!(table.start[0], ["Region", "Sum"]);

        let name = engine.table_file_name(id, 1).unwrap();
        assert_eq!(name, "costs table 1.csv");
        let target = temp.path().join(name);
        assert_eq!(engine.export_table(id, 1, &target).unwrap().guarded, 1);
        let saved = fs::read_to_string(&target).unwrap();
        assert!(
            saved.starts_with("\u{feff}Region,Sum\r\n'=1+1,\"4,12,000\"\r\n"),
            "{saved}"
        );
        assert!(saved.contains("Source,costs.csv,"));
        let sheet = engine.list_tables(id_of(&engine, "sheet.xlsx")).unwrap();
        assert!(sheet.tables[0].place.starts_with("Sheet \""));
        // Neither a table that is not there nor a place in Neofile's own folder.
        let other = temp.path().join("other.csv");
        assert!(engine.export_table(id, 2, &other).is_err() && !other.exists());
        let own = temp.path().join("data").join("t.csv");
        assert!(engine.export_table(id, 1, &own).is_err() && !own.exists());

        // A PDF names the page. The second page has no lines in its table, and the file says so.
        let pdf = id_of(&engine, "price list.pdf");
        let list = engine.list_tables(pdf).unwrap();
        let found: Vec<_> = list
            .tables
            .iter()
            .map(|t| (t.place.as_str(), t.doubt))
            .collect();
        assert_eq!(
            found[..3],
            [
                ("Page 1, table 1", None),
                ("Page 1, table 2", None),
                ("Page 2, table 1", Some("gaps")),
            ]
        );
        let target = temp.path().join("page 2.csv");
        engine.export_table(pdf, 3, &target).unwrap();
        let saved = fs::read_to_string(&target).unwrap();
        assert!(
            saved.contains("\r\nMooring rope,3,425.00,\"1,275.00\"\r\n"),
            "{saved}"
        );
        assert!(saved.contains("Source,price list.pdf,\"Page 2, table 1\",The columns were"));

        let broken = engine.list_tables(id_of(&engine, "broken.docx")).unwrap();
        assert!(broken.problem.is_some() && broken.tables.is_empty());
        assert!(engine.list_tables(id_of(&engine, "notes.txt")).is_err());
    }

    /// Pictures of pages, in English, in Hindi, and one that lies on its side.
    #[test]
    #[ignore = "needs the worker programs and Tesseract, see scripts/check.mjs"]
    fn real_scanned_pages_are_read_and_found() {
        let temp = tempfile::tempdir().unwrap();
        let pages = temp.path().join("pages");
        let test = std::env::current_exe().unwrap();
        let reader = test
            .ancestors()
            .skip(1)
            .find_map(|app| Worker::beside(app, None, pages.clone()))
            .expect("build the worker programs first");
        assert!(reader.reads_scans(), "build Tesseract first");
        let scan = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/extract-pdf/tests/fixtures/scan.pdf"
        );
        let file = File::open(scan).unwrap();
        let read = |languages: &[&str]| {
            let languages: Vec<String> = languages.iter().map(|&code| code.into()).collect();
            let mut found = Vec::new();
            let result = reader.read(
                &file,
                "scan.pdf",
                &languages,
                &AtomicBool::new(false),
                &mut |passage| found.push(passage),
            );
            (result, found)
        };
        let (result, found) = read(&[]);
        assert_eq!(result, Ok(false));
        assert!(found.iter().all(|passage| passage.text.is_empty()));
        let (result, found) = read(&["eng", "hin"]);
        assert_eq!((result, found.len()), (Ok(true), 4));
        assert!(found[0].text.contains("Payment of 4,250 rupees"));
        assert!(found[1].text.contains("किराया"));
        assert!(
            found
                .iter()
                .all(|passage| passage.place.confidence > Some(80.0))
        );
        // The smallest choice in Settings is enough for ordinary pages.
        reader.limit_memory(Some(256 << 20));
        let (result, found) = read(&["eng", "hin"]);
        assert_eq!((result, found.len()), (Ok(true), 4));
        // A photo, taken with the phone on its side.
        assert!(reader.reads_picture("IMG_0412.JPG") && !reader.reads("IMG_0412.JPG"));
        let photo = File::open(Path::new(scan).with_file_name("photo.jpg")).unwrap();
        let mut found = Vec::new();
        let result = reader.read(
            &photo,
            "IMG_0412.JPG",
            &["eng".into()],
            &AtomicBool::new(false),
            &mut |passage| found.push(passage),
        );
        assert_eq!((result, found.len()), (Ok(true), 1));
        assert!(found[0].text.contains("Invoice 0412, 14 March 2026"));
        assert_eq!(found[0].place.number, None);
        reader.rest();
        assert_eq!(fs::read_dir(pages).unwrap().count(), 0);
    }

    /// Sound and video through the real worker, found by what they say about themselves.
    #[test]
    #[ignore = "needs the worker programs, see scripts/check.mjs"]
    fn real_recordings_are_described_and_found() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("files");
        fs::create_dir(&folder).unwrap();
        let samples =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/media-info/tests/fixtures");
        for name in ["same-size.mp3", "h264-aac.mp4", "vorbis.ogg"] {
            fs::copy(samples.join(name), folder.join(name)).unwrap();
        }
        fs::write(folder.join("empty-promise.mp3"), "not music").unwrap();
        let engine = open(temp.path());
        let job = scan(&engine, &folder, JobKind::Texts);
        assert_eq!((job.state, job.files_seen), (JobState::Completed, 4));
        let found = |text: &str| {
            let query = SearchQuery {
                text: text.into(),
                ..SearchQuery::default()
            };
            let hits = engine.with(|index| index.search_contents(&query)).unwrap();
            hits.items
                .into_iter()
                .map(|hit| (hit.file.name, hit.place.label.unwrap()))
                .collect::<Vec<_>>()
        };
        let video = ("h264-aac.mp4".to_owned(), "About this video".to_owned());
        assert_eq!(found("H.264"), [video]);
        let sound = (
            "same-size.mp3".to_owned(),
            "About this recording".to_owned(),
        );
        assert_eq!(found("mp3"), [sound]);
        assert_eq!(found("length").len(), 3);
        let rows = indexed(&engine);
        let broken = rows.iter().find(|row| row.name == "empty-promise.mp3");
        let broken = engine
            .with(|index| index.get_file(broken.unwrap().id))
            .unwrap();
        assert!(broken.text.unwrap().problem.is_some());
    }

    #[test]
    fn a_description_leaves_out_what_the_file_does_not_say() {
        let name = |name: &str| Some(worker::Name(name.to_owned()));
        let song = worker::Media {
            format: "MP3".into(),
            duration: Some(Duration::from_millis(225_600)),
            title: name("Harbour lights"),
            artist: name("The Example Band"),
            audio: vec![worker::Audio {
                codec: Some("MP3".into()),
                channels: Some(2),
                sample_rate: Some(44_100),
            }],
            ..worker::Media::default()
        };
        assert_eq!(
            description(&song).text,
            "Title: Harbour lights\nArtist: The Example Band\nLength: 3:46\nFormat: MP3, stereo, 44.1 kHz"
        );
        let film = worker::Media {
            format: "Matroska".into(),
            duration: Some(Duration::from_secs(5_405)),
            duration_estimated: true,
            video: vec![worker::Video {
                codec: Some("H.265".into()),
                resolution: Some((1920, 1080)),
            }],
            ..worker::Media::default()
        };
        assert_eq!(
            description(&film).text,
            "Length: about 1:30:05\nFormat: Matroska, H.265, 1920 × 1080"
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
