//! The worker's side. Runs in its own process, so a crash here costs one document.

use crate::convert;
use neofile_extract_office as office;
use neofile_extract_pdf as pdf;
use neofile_extract_worker::kind_of;
use neofile_extract_worker::platform::{self, Input};
use neofile_extract_worker::protocol::{
    Bytes, Failure, Item, Kind, Name, Part, Place, Reply, Request, Rows, Setup, Summary, Task,
    VERSION, read_line, write_line,
};
use neofile_media_info as media;
use neofile_tables as tables;
use neofile_zip_read as zip;
use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, panic, process, thread};

/// Deeply nested files use a lot of stack. Running out ends the process, so be generous.
const STACK: usize = 64 << 20;
/// Requests are short: the longest holds the numbers of the items to unpack.
const LONGEST: u64 = 1 << 20;
/// Items are sent together once they are about this large.
const BATCH: usize = 64 << 10;
/// Roughly what an item needs besides its text.
const ITEM: usize = 200;

struct Job {
    id: u64,
    task: Task,
    file: File,
    cancel: Arc<AtomicBool>,
}

/// Serves requests until standard input closes. `limit_memory` sets the process's memory limit.
pub fn run(limit_memory: impl Fn(usize) -> bool) {
    // The default message could quote the document.
    panic::set_hook(Box::new(|_| {}));
    let alone = platform::close_inherited_files().is_ok();
    let mut input = BufReader::new(Input::new());
    let Some(Request::Setup(setup)) = read_line(&mut input, LONGEST) else {
        process::exit(2);
    };
    // All before any document arrives.
    let safe = alone
        && setup.version == VERSION
        && platform::no_crash_reports().is_ok()
        && limit_memory(setup.limits.memory_bytes);
    if !safe {
        say(&Reply::Refused);
        process::exit(2);
    }
    say(&Reply::Ready);

    let (give, jobs) = channel::<Job>();
    let current = Mutex::new((0, Arc::new(AtomicBool::new(false))));
    thread::spawn(move || {
        while let Some(request) = read_line(&mut input, LONGEST) {
            let mut current = current.lock().unwrap_or_else(PoisonError::into_inner);
            match request {
                Request::Extract { id, task, file } => {
                    let Some(file) = input.get_mut().take_file(file) else {
                        break;
                    };
                    let cancel = Arc::new(AtomicBool::new(false));
                    *current = (id, Arc::clone(&cancel));
                    let job = Job {
                        id,
                        task,
                        file,
                        cancel,
                    };
                    if give.send(job).is_err() {
                        break;
                    }
                }
                // Too late for any other document.
                Request::Cancel { id } if id == current.0 => {
                    current.1.store(true, Ordering::Relaxed);
                }
                Request::Cancel { .. } => {}
                Request::Setup(_) => break,
            }
        }
        // The app closed the pipe or is gone. The PDF reader may be too, and then only this process
        // can delete the temporary files.
        let current = current.lock().unwrap_or_else(PoisonError::into_inner);
        current.1.store(true, Ordering::Relaxed);
        pdf::wait_until_deleted();
        process::exit(3);
    });

    let work = thread::Builder::new().stack_size(STACK).spawn(move || {
        // A worker that was killed could not do this itself.
        if let Some(ocr) = &setup.ocr {
            pdf::clear_leftovers(&ocr.temporary);
        }
        for job in jobs {
            serve(&setup, &job);
        }
    });
    let _ = work.map(|work| work.join());
    process::exit(4);
}

/// The app is gone when this fails, so there is no point in going on. Not for use while a PDF is read.
fn say(reply: &Reply) {
    if try_say(reply).is_err() {
        pdf::wait_until_deleted();
        process::exit(3);
    }
}

fn try_say(reply: &Reply) -> io::Result<()> {
    let mut line = Vec::new();
    write_line(&mut line, reply)?;
    let mut stdout = io::stdout().lock();
    stdout.write_all(&line)?;
    stdout.flush()
}

fn serve(setup: &Setup, job: &Job) {
    let id = job.id;
    say(&Reply::Started { id });
    let mut out = Out {
        id,
        cancel: &job.cancel,
        items: Vec::new(),
        bytes: 0,
        count: 0,
    };
    let result = match &job.task {
        Task::Read(Kind::Pdf) => read_pdf(setup, job, false, &mut out),
        Task::Read(Kind::Picture) => read_pdf(setup, job, true, &mut out),
        Task::Read(Kind::Media) => describe(setup, job, &mut out),
        Task::Read(kind @ (Kind::Zip | Kind::Rar)) => list_archive(setup, job, *kind, &mut out),
        &Task::Read(kind) => read_office(setup, job, kind, &mut out),
        &Task::Tables(kind) => read_tables(setup, job, kind, &mut out),
        Task::ZipDocuments => read_zip(setup, job, &mut out),
        Task::ZipItems { numbers, bytes } => unpack(setup, job, numbers, *bytes, &mut out),
    };
    out.send();
    say(&match result {
        Ok(summary) => Reply::Done {
            id,
            summary: Summary {
                items: out.count,
                ..summary
            },
        },
        Err(failure) => Reply::Failed { id, failure },
    });
}

/// Collects items, because sending each row of a large sheet on its own is slow.
struct Out<'a> {
    id: u64,
    cancel: &'a AtomicBool,
    items: Vec<Item>,
    bytes: usize,
    count: u64,
}

impl Out<'_> {
    fn push(&mut self, item: Item) {
        self.bytes += ITEM
            + match &item {
                Item::Text(part) => part.text.len(),
                Item::Entry(entry) => entry.name.0.len(),
                Item::Rows(rows) => rows.size().1,
                Item::Bytes { bytes, .. } => bytes.0.len(),
                Item::Inside(name) => name.0.len(),
                // At most a few KB.
                Item::Media(_) | Item::Table(_) | Item::ItemEnd { .. } => 0,
            };
        self.items.push(item);
        self.count += 1;
        if self.bytes >= BATCH {
            self.send();
        }
    }

    fn send(&mut self) {
        self.bytes = 0;
        if !self.items.is_empty() {
            let said = try_say(&Reply::Items {
                id: self.id,
                items: std::mem::take(&mut self.items),
            });
            if said.is_err() {
                // The app is gone. A PDF has to stop first, so that its temporary files are deleted.
                self.cancel.store(true, Ordering::Relaxed);
            }
        }
    }
}

fn read_office(setup: &Setup, job: &Job, kind: Kind, out: &mut Out) -> Result<Summary, Failure> {
    let kind = convert::office_kind(kind).ok_or(Failure::Internal)?;
    let summary = office::extract(
        &job.file,
        kind,
        &convert::office_limits(&setup.limits),
        &|| job.cancel.load(Ordering::Relaxed),
        &mut |part| {
            out.push(Item::Text(Part {
                place: convert::place(part.place),
                text: part.text.to_owned(),
            }));
        },
    )
    .map_err(convert::reason)?;
    Ok(Summary {
        items: 0,
        truncated: summary.truncated,
        incomplete: summary.skipped,
        encoding: summary.encoding.map(str::to_owned),
        encoding_guessed: summary.encoding_guessed,
        replaced: summary.replaced,
    })
}

/// Reads only what the file says about itself.
fn describe(setup: &Setup, job: &Job, out: &mut Out) -> Result<Summary, Failure> {
    let limits = media::Limits {
        time: setup.limits.time.min(media::Limits::default().time),
        ..media::Limits::default()
    };
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let found = media::read(&job.file, &limits, &cancelled).map_err(convert::media_failure)?;
    let incomplete = u64::from(found.incomplete);
    out.push(Item::Media(convert::media(found)));
    Ok(Summary {
        incomplete,
        ..Summary::default()
    })
}

fn list_archive(setup: &Setup, job: &Job, kind: Kind, out: &mut Out) -> Result<Summary, Failure> {
    let limits = convert::office_limits(&setup.limits);
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let listing = match kind {
        Kind::Rar => office::list_rar(&job.file, &limits, &cancelled),
        _ => office::list_zip(&job.file, &limits, &cancelled),
    }
    .map_err(convert::reason)?;
    let truncated = listing.partial;
    for entry in listing.entries {
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        out.push(Item::Entry(convert::entry(entry)));
    }
    Ok(Summary {
        truncated,
        ..Summary::default()
    })
}

/// The most text in one row of a table. No program shows more, and a message must not grow without end.
const ROW: usize = 1 << 20;

fn read_tables(setup: &Setup, job: &Job, kind: Kind, out: &mut Out) -> Result<Summary, Failure> {
    if kind == Kind::Pdf {
        return read_pdf_tables(setup, job, out);
    }
    let kind = convert::office_kind(kind).ok_or(Failure::Internal)?;
    let limits = convert::table_limits(&setup.limits);
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let mut cut = false;
    let summary = tables::read(&job.file, kind, &limits, &cancelled, &mut |table| {
        cut |= push_table(table, out);
    })
    .map_err(convert::reason)?;
    Ok(Summary {
        items: 0,
        truncated: summary.truncated || cut,
        incomplete: summary.skipped,
        encoding: None,
        encoding_guessed: summary.encoding_guessed,
        replaced: summary.replaced,
    })
}

/// Sends one table, and says whether a row was too long to send it whole.
fn push_table(mut table: tables::Table, out: &mut Out) -> bool {
    let size = |row: &Vec<String>| row.iter().map(String::len).sum::<usize>();
    let long = table.rows.iter().position(|row| size(row) > ROW);
    if let Some(long) = long {
        table.rows.truncate(long);
        table.truncated = true;
    }
    out.push(Item::Table(convert::table(&table)));
    let mut rows = Vec::new();
    let mut bytes = 0;
    for row in table.rows {
        bytes += size(&row) + row.len() * 3;
        rows.push(row);
        if bytes >= BATCH {
            bytes = 0;
            out.push(Item::Rows(Rows(std::mem::take(&mut rows))));
        }
    }
    if !rows.is_empty() {
        out.push(Item::Rows(Rows(rows)));
    }
    long.is_some()
}

/// Pages that are pictures count as incomplete: a table there is not found.
fn read_pdf_tables(setup: &Setup, job: &Job, out: &mut Out) -> Result<Summary, Failure> {
    let options = pdf::Options {
        tables: true,
        limits: convert::pdf_limits(&setup.limits.pdf),
        ..pdf::Options::default()
    };
    let limits = convert::table_limits(&setup.limits);
    let (mut tables, mut cells, mut bytes) =
        (limits.tables, limits.cells, limits.file.output_bytes);
    let mut summary = Summary::default();
    let full = Cell::new(false);
    let result = pdf::extract(&pdf_reader()?, &job.file, &options, &job.cancel, |page| {
        if full.get() {
            return;
        }
        summary.incomplete += u64::from(page.problem.is_some());
        for (number, table) in (1..).zip(page.tables) {
            let all = || table.rows.iter().flatten();
            let own_cells = all().count();
            let own_bytes: usize = all().map(String::len).sum();
            if tables == 0 || own_cells > cells || own_bytes > bytes {
                full.set(true);
                // The only way to stop the reader early.
                job.cancel.store(true, Ordering::Relaxed);
                return;
            }
            tables -= 1;
            cells -= own_cells;
            bytes -= own_bytes;
            summary.truncated |= push_table(convert::pdf_table(table, page.number, number), out);
        }
        out.send();
    });
    // What came before a time limit is good.
    let ended = matches!(
        result,
        Err(pdf::Failure::TooManyPages | pdf::Failure::TimeLimit)
    );
    summary.truncated |= full.get() || ended;
    match result {
        Err(failure) if !full.get() && !ended => Err(convert::failure(failure)),
        _ => Ok(summary),
    }
}

/// Sends the text of a document only once all of it was read, so that nothing has to be taken back.
fn read_zip(setup: &Setup, job: &Job, out: &mut Out) -> Result<Summary, Failure> {
    let limits = convert::zip_limits(&setup.limits);
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let end = Instant::now() + limits.time;
    let mut summary = Summary::default();
    let mut current = Vec::new();
    // Text of PDFs, which the ZIP reader does not see and so does not count.
    let mut left = limits.output_bytes;
    let mut lost_pdf = false;
    let report = zip::read_documents(
        &job.file,
        &limits,
        &cancelled,
        &|entry| match kind_of(entry.name.rsplit('/').next().unwrap_or_default()) {
            Some(Kind::Pdf) => zip::Pick::Bytes,
            _ => zip::by_name(entry),
        },
        &mut |event| match event {
            zip::Event::Start { entry, .. } => {
                current = vec![Item::Inside(Name(entry.name.clone()))];
            }
            zip::Event::Text(part) => current.push(Item::Text(Part {
                place: convert::place(part.place),
                text: part.text.to_owned(),
            })),
            zip::Event::Bytes(bytes) => {
                let time = end.saturating_duration_since(Instant::now());
                match read_packed_pdf(setup, job, bytes, time, &mut left, &mut current) {
                    Ok(found) => {
                        summary.truncated |= found.truncated;
                        summary.incomplete += found.incomplete;
                    }
                    Err(_) => lost_pdf = true,
                }
            }
            zip::Event::End(result) => {
                let read = std::mem::take(&mut current);
                if std::mem::take(&mut lost_pdf) {
                    summary.incomplete += 1;
                } else if let Ok(found) = result {
                    if let Some(found) = found {
                        summary.truncated |= found.truncated;
                        summary.incomplete += found.skipped;
                    }
                    read.into_iter().for_each(|item| out.push(item));
                }
            }
        },
    )
    .map_err(convert::reason)?;
    summary.truncated |= report.stopped.is_some();
    summary.incomplete += report.failed;
    Ok(summary)
}

/// A PDF from a ZIP goes on to the PDF reader without touching the disk. That is why its scanned pages are not
/// read: Tesseract would need a file for each.
fn read_packed_pdf(
    setup: &Setup,
    job: &Job,
    bytes: Vec<u8>,
    time: Duration,
    left: &mut usize,
    items: &mut Vec<Item>,
) -> Result<Summary, Failure> {
    let usual = convert::pdf_limits(&setup.limits.pdf);
    let options = pdf::Options {
        limits: pdf::Limits {
            total_time: usual.total_time.min(time),
            page_text_bytes: usual.page_text_bytes.min(*left),
            ..usual
        },
        ..pdf::Options::default()
    };
    let mut summary = Summary::default();
    let result = pdf::extract_bytes(&pdf_reader()?, bytes, &options, &job.cancel, |page| {
        if page.text.len() > *left {
            summary.truncated = true;
            return;
        }
        *left -= page.text.len();
        summary.incomplete += u64::from(page.problem.is_some());
        items.push(pdf_page(page));
    });
    match result {
        Ok(_) => Ok(summary),
        // The pages that were read are good.
        Err(pdf::Failure::TimeLimit | pdf::Failure::TooManyPages) => {
            summary.truncated = true;
            Ok(summary)
        }
        Err(failure) => Err(convert::failure(failure)),
    }
}

fn pdf_page(page: pdf::Page) -> Item {
    Item::Text(Part {
        place: Place::Page {
            number: page.number,
            confidence: match page.source {
                pdf::Source::Text => None,
                pdf::Source::Ocr { confidence } => Some(confidence),
            },
            problem: page.problem.map(convert::problem),
        },
        text: page.text,
    })
}

fn unpack(
    setup: &Setup,
    job: &Job,
    numbers: &[usize],
    bytes: u64,
    out: &mut Out,
) -> Result<Summary, Failure> {
    let limits = zip::UnpackLimits {
        list: convert::office_limits(&setup.limits),
        bytes,
        time: setup.limits.unpack_time,
    };
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    zip::stream(
        &job.file,
        numbers,
        &limits,
        &cancelled,
        &mut |number, piece| {
            out.push(match piece {
                zip::Piece::Bytes(bytes) => Item::Bytes {
                    number,
                    bytes: Bytes(bytes.to_vec()),
                },
                zip::Piece::End(result) => Item::ItemEnd {
                    number,
                    failure: result.err().map(convert::reason),
                },
            });
        },
    )
    .map_err(convert::reason)?;
    Ok(Summary::default())
}

fn read_pdf(setup: &Setup, job: &Job, picture: bool, out: &mut Out) -> Result<Summary, Failure> {
    let options = pdf::Options {
        ocr: setup.ocr.clone().map(convert::ocr),
        picture,
        tables: false,
        small_picture: None,
        limits: convert::pdf_limits(&setup.limits.pdf),
    };
    let mut left = setup.limits.output_bytes;
    let mut summary = Summary::default();
    let full = Cell::new(false);
    let result = pdf::extract(
        &pdf_reader()?,
        &job.file,
        &options,
        &job.cancel,
        |mut page| {
            if full.get() {
                return;
            }
            if page.text.len() > left {
                page.text.truncate(page.text.floor_char_boundary(left));
                page.problem = Some(pdf::Problem::TextLimit);
                full.set(true);
                // The only way to stop the reader early.
                job.cancel.store(true, Ordering::Relaxed);
            }
            left -= page.text.len();
            summary.incomplete += u64::from(page.problem.is_some());
            out.push(pdf_page(page));
            // Pages can take seconds each, so none waits for the next.
            out.send();
        },
    );
    summary.truncated = full.get() || result == Err(pdf::Failure::TooManyPages);
    match result {
        Err(failure) if !summary.truncated => Err(convert::failure(failure)),
        _ => Ok(summary),
    }
}

/// Next to this program, and never searched for anywhere else.
fn pdf_reader() -> Result<PathBuf, Failure> {
    let name = format!("neofile-extract-pdf{}", env::consts::EXE_SUFFIX);
    let this = env::current_exe().map_err(|_| Failure::NotAvailable)?;
    let path = this.with_file_name(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(Failure::NotAvailable)
    }
}
