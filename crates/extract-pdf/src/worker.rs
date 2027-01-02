//! The worker's side. Runs in its own process, so a crash here costs one page at most.

use crate::image::{self, Drawn};
use crate::photo;
use crate::platform;
use crate::scratch;
use crate::small;
use crate::tables;
use crate::tesseract::{self, Outcome, Place};
use crate::wire::{Reply, Request};
use crate::{Failure, Page, Problem, Source};
use hayro::hayro_syntax::Pdf;
use pdf_oxide::document::PdfDocument;
use pdf_oxide::extractors::auto::PageKind;
use pdf_oxide::extractors::warnings::WarningCategory;
use pdf_oxide::page_read_options::{PageReadOptions, RunningArtifacts};
use std::io::{self, BufRead, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::process;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

/// Deeply nested files use a lot of stack. Running out ends the process, so be generous.
const STACK: usize = 64 * 1024 * 1024;

/// Serves one request from standard input. `limit_memory` sets the process's memory limit.
pub fn run(limit_memory: impl Fn(usize) -> bool) {
    // The default message could quote the document.
    panic::set_hook(Box::new(|_| {}));
    let Some((request, bytes)) = receive(&limit_memory) else {
        process::exit(2);
    };
    // The caller closes the pipe to stop this worker, and so does its end.
    if let Some(folder) = &request.scratch {
        let _ = SCRATCH.set(folder.clone());
    }
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        quit(3);
    });
    let work = thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || serve(&request, bytes))
        .map(|thread| thread.join());
    quit(if matches!(work, Ok(Ok(()))) { 0 } else { 4 });
}

/// The folder for Tesseract's temporary files.
static SCRATCH: OnceLock<PathBuf> = OnceLock::new();

/// Ends Tesseract, deletes its files and then ends this process. When the caller is gone, two threads
/// notice it at about the same time. The second one waits here, or it would end the process while the
/// first is still deleting.
fn quit(code: i32) -> ! {
    static QUITTING: Mutex<()> = Mutex::new(());
    let _first = QUITTING.lock();
    tesseract::stop();
    // The caller does this too, unless it is gone. Then nobody waits for this process, so it can be
    // patient with a virus scanner that is still looking at a file.
    if let Some(folder) = SCRATCH.get() {
        scratch::delete(folder, scratch::PATIENCE);
    }
    process::exit(code)
}

fn receive(limit_memory: &impl Fn(usize) -> bool) -> Option<(Request, Arc<Vec<u8>>)> {
    let mut stdin = io::stdin().lock();
    let mut line = Vec::new();
    stdin
        .by_ref()
        .take(64 * 1024)
        .read_until(b'\n', &mut line)
        .ok()?;
    let request: Request = serde_json::from_slice(&line).ok()?;
    // Before any of the document arrives. Without this a crash could send parts of it to Microsoft.
    let tesseract = request.ocr.as_ref().map(|ocr| ocr.program.as_path());
    if platform::no_crash_reports(tesseract).is_err() {
        say(&Reply::Failed(Failure::NotAvailable));
        return None;
    }
    if !limit_memory(request.limits.memory_bytes) {
        return None;
    }
    let size = usize::try_from(request.bytes).ok()?;
    let mut bytes = Vec::new();
    // Too large for the memory limit: say so instead of dying.
    if bytes.try_reserve_exact(size).is_err() {
        say(&Reply::Failed(Failure::TooLarge));
        return None;
    }
    stdin.take(request.bytes).read_to_end(&mut bytes).ok()?;
    (bytes.len() == size).then(|| (request, Arc::new(bytes)))
}

/// The caller is gone when this fails, so there is no point in going on.
fn say(reply: &Reply) {
    let mut line = serde_json::to_vec(reply).unwrap_or_default();
    line.push(b'\n');
    let mut stdout = io::stdout().lock();
    if stdout
        .write_all(&line)
        .and_then(|()| stdout.flush())
        .is_err()
    {
        quit(3);
    }
}

fn serve(request: &Request, bytes: Arc<Vec<u8>>) {
    say(&match read(request, bytes) {
        Ok(()) => Reply::Done,
        Err(failure) => Reply::Failed(failure),
    });
}

fn read(request: &Request, mut bytes: Arc<Vec<u8>>) -> Result<(), Failure> {
    if let Some(bytes) = Arc::get_mut(&mut bytes).filter(|_| request.tables) {
        tables::without_marks(bytes);
    }
    if let Some(side) = request.small_picture {
        return small_picture(request, bytes, side);
    }
    if request.picture {
        return read_picture(request, &bytes);
    }
    // Readers accept a header that is not at the very start, so this does too.
    let start = &bytes[..bytes.len().min(1024)];
    if !start.windows(5).any(|window| window == b"%PDF-") {
        return Err(Failure::NotAPdf);
    }
    // By default the engine reads other pages too, to recognise repeated headings. Then one bad page
    // would stop them all, and a page could read differently after a restart.
    let alone = PageReadOptions::default().with_running_artifacts(RunningArtifacts::Off);
    let document = guarded(|| PdfDocument::from_bytes(Arc::clone(&bytes)).ok())
        .ok_or(Failure::NotAPdf)?
        .with_page_read_options(alone);
    // An empty password has been tried already.
    if document.is_encrypted() && !document.is_authenticated() {
        return Err(Failure::PasswordNeeded);
    }
    let pages = guarded(|| document.page_count().ok()).ok_or(Failure::NotAPdf)?;
    let pages = u32::try_from(pages).map_err(|_| Failure::TooManyPages)?;
    if pages == 0 {
        return Err(Failure::NotAPdf);
    }
    say(&Reply::Opened(pages));

    // Counting the pages has read the page list, so most repairs of the file are known by now.
    let mut repaired = Damage::of(&document).repaired;

    // Opened a second time, by the drawing engine, only when a page needs a picture.
    let mut drawing: Option<Option<Pdf>> = None;
    for number in request.first_page..=pages {
        if number > request.limits.pages {
            return Err(Failure::TooManyPages);
        }
        let index = number as usize - 1;
        if request.tables {
            say(&Reply::Part(page_tables(request, &document, index, number)));
            continue;
        }
        let mut page = stored_text(&document, index, number);
        if page.problem == Some(Problem::NeedsOcr) && request.ocr.is_some() {
            let pdf = drawing
                .get_or_insert_with(|| guarded(|| Pdf::new(Arc::clone(&bytes)).ok()))
                .as_ref();
            recognise(request, pdf, index, &mut page);
        }
        // The engines pass over what they cannot read, and the page would look blank or whole.
        let damage = Damage::of(&document);
        repaired |= damage.repaired;
        let lost = damage.skipped || (repaired && page.text.trim().is_empty());
        if page.problem.is_none() && lost {
            page.problem = Some(Problem::Unreadable);
        }
        clean(&mut page, request.limits.page_text_bytes);
        say(&Reply::Part(page));
    }
    Ok(())
}

/// Only the first page is looked at, and it is the only one that is announced.
fn small_picture(request: &Request, bytes: Arc<Vec<u8>>, side: u32) -> Result<(), Failure> {
    let small = if request.picture {
        guarded(|| small::of_photo(&bytes, side, request.limits.memory_bytes))
    } else {
        guarded(|| small::of_page(&Pdf::new(bytes).ok()?, side))
    };
    say(&Reply::Opened(1));
    say(&Reply::Part(Page {
        number: 1,
        text: String::new(),
        source: Source::Text,
        problem: small.is_none().then_some(Problem::Unreadable),
        tables: Vec::new(),
        small,
    }));
    Ok(())
}

/// A picture is a document with one page.
fn read_picture(request: &Request, bytes: &[u8]) -> Result<(), Failure> {
    if request.first_page != 1 || !photo::is_known(bytes) {
        return Err(Failure::NotAPdf);
    }
    let mut page = Page {
        number: 1,
        text: String::new(),
        source: Source::Text,
        problem: Some(Problem::NeedsOcr),
        tables: Vec::new(),
        small: None,
    };
    if let (Some(ocr), Some(scratch)) = (&request.ocr, &request.scratch) {
        page.problem = None;
        let drawn = panic::catch_unwind(|| photo::open(bytes, request.limits.memory_bytes))
            .unwrap_or(Err(Failure::NotAPdf))?;
        say(&Reply::Opened(1));
        if let Drawn::Picture(picture) = drawn {
            let place = Place {
                scratch,
                memory_bytes: request.limits.ocr_memory_bytes,
            };
            match tesseract::read_photo(ocr, &place, &picture, request.limits.ocr_time) {
                Outcome::Read { text, confidence } => {
                    page.text = text;
                    page.source = Source::Ocr { confidence };
                }
                Outcome::Late => page.problem = Some(Problem::TimeLimit),
                Outcome::Failed => page.problem = Some(Problem::OcrFailed),
            }
        }
    } else {
        say(&Reply::Opened(1));
    }
    clean(&mut page, request.limits.page_text_bytes);
    say(&Reply::Part(page));
    Ok(())
}

/// What the text engine noted since it was last asked.
struct Damage {
    /// The file is damaged and was pieced together, so an empty page may not be a blank one.
    repaired: bool,
    /// Something on the page was left out.
    skipped: bool,
}

impl Damage {
    fn of(document: &PdfDocument) -> Self {
        let notes = document.take_structured_warnings();
        let any =
            |kinds: &[WarningCategory]| notes.iter().any(|note| kinds.contains(&note.category));
        Self {
            repaired: any(&[WarningCategory::XrefRecovery, WarningCategory::EofPremature]),
            skipped: any(&[
                WarningCategory::ContentSkipped,
                WarningCategory::OperatorCapExceeded,
                WarningCategory::FontLoadFailed,
            ]),
        }
    }
}

/// A panic in an engine is a failure of this page only.
fn guarded<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

fn stored_text(document: &PdfDocument, index: usize, number: u32) -> Page {
    let text = guarded(|| document.extract_text(index).ok());
    let kind = guarded(|| document.classify_page(index).ok()).map(|page| page.kind);
    // A page that mixes text with smaller pictures keeps its text; its pictures are not read.
    let problem = match (&text, kind) {
        (_, Some(PageKind::Scanned | PageKind::Mixed)) => Some(Problem::NeedsOcr),
        // Broken text may still draw correctly.
        (None, _) => Some(Problem::NeedsOcr),
        (Some(_), None) => Some(Problem::Unreadable),
        (Some(_), Some(_)) => None,
    };
    Page {
        number,
        text: text.unwrap_or_default(),
        source: Source::Text,
        problem,
        tables: Vec::new(),
        small: None,
    }
}

fn page_tables(request: &Request, document: &PdfDocument, index: usize, number: u32) -> Page {
    let found = guarded(|| tables::on_page(document, index, request.limits.page_text_bytes));
    let picture = || {
        let kind = guarded(|| document.classify_page(index).ok()).map(|page| page.kind);
        matches!(kind, Some(PageKind::Scanned | PageKind::Mixed))
    };
    let skipped = Damage::of(document).skipped;
    let problem = match &found {
        None => Some(Problem::Unreadable),
        Some((_, true)) => Some(Problem::TextLimit),
        Some((tables, _)) if tables.is_empty() && picture() => Some(Problem::NeedsOcr),
        Some(_) => skipped.then_some(Problem::Unreadable),
    };
    Page {
        number,
        text: String::new(),
        source: Source::Text,
        problem,
        tables: found.map(|(tables, _)| tables).unwrap_or_default(),
        small: None,
    }
}

/// Replaces the text of `page` with what OCR reads. On failure the stored text stays.
fn recognise(request: &Request, pdf: Option<&Pdf>, index: usize, page: &mut Page) {
    let (Some(ocr), Some(scratch)) = (&request.ocr, &request.scratch) else {
        return;
    };
    let place = Place {
        scratch,
        memory_bytes: request.limits.ocr_memory_bytes,
    };
    let drawn = pdf.and_then(|pdf| guarded(|| image::draw(pdf, index)));
    let missing;
    let outcome = match drawn {
        None => {
            page.problem = Some(Problem::Unreadable);
            return;
        }
        Some((Drawn::Blank, complete)) => {
            page.problem = (!complete).then_some(Problem::Unreadable);
            return;
        }
        Some((Drawn::Picture(picture), complete)) => {
            missing = (!complete).then_some(Problem::Unreadable);
            tesseract::read(ocr, &place, picture, request.limits.ocr_time)
        }
    };
    match outcome {
        Outcome::Read { text, confidence } => {
            page.problem = missing;
            page.source = Source::Ocr { confidence };
            if text.is_empty() {
                return;
            }
            // A stamp or heading stored as text is exact, so keep it if OCR did not see the same.
            let missed: Vec<&str> = page
                .text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !text.contains(line))
                .collect();
            page.text = missed
                .into_iter()
                .chain([text.as_str()])
                .collect::<Vec<_>>()
                .join("\n");
        }
        Outcome::Late => page.problem = Some(Problem::TimeLimit),
        Outcome::Failed => page.problem = Some(Problem::OcrFailed),
    }
}

/// Text goes to a database and a screen: no control characters, and no more than the limit.
fn clean(page: &mut Page, limit: usize) {
    page.text
        .retain(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'));
    if page.text.len() > limit {
        page.text.truncate(page.text.floor_char_boundary(limit));
        page.problem = Some(Problem::TextLimit);
    }
    let end = page.text.trim_end().len();
    page.text.truncate(end);
}
