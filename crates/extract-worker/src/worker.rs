//! The worker's side. Runs in its own process, so a crash here costs one document.

use crate::convert;
use nearfold_extract_office as office;
use nearfold_extract_pdf as pdf;
use nearfold_extract_worker::platform::{self, Input};
use nearfold_extract_worker::protocol::{
    Failure, Item, Kind, Part, Place, Reply, Request, Setup, Summary, VERSION, read_line,
    write_line,
};
use nearfold_media_info as media;
use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::{env, panic, process, thread};

/// Deeply nested files use a lot of stack. Running out ends the process, so be generous.
const STACK: usize = 64 << 20;
/// Requests are short: the longest holds a few paths.
const LONGEST: u64 = 1 << 20;
/// Items are sent together once they are about this large.
const BATCH: usize = 64 << 10;
/// Roughly what an item needs besides its text.
const ITEM: usize = 200;

struct Job {
    id: u64,
    kind: Kind,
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
                Request::Extract { id, kind, file } => {
                    let Some(file) = input.get_mut().take_file(file) else {
                        break;
                    };
                    let cancel = Arc::new(AtomicBool::new(false));
                    *current = (id, Arc::clone(&cancel));
                    let job = Job {
                        id,
                        kind,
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
    let result = match job.kind {
        Kind::Pdf | Kind::Picture => read_pdf(setup, job, &mut out),
        Kind::Media => describe(setup, job, &mut out),
        Kind::Zip => list_zip(setup, job, &mut out),
        kind => read_office(setup, job, kind, &mut out),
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
                // At most a few KB, and there is only one.
                Item::Media(_) => 0,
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

fn list_zip(setup: &Setup, job: &Job, out: &mut Out) -> Result<Summary, Failure> {
    let limits = convert::office_limits(&setup.limits);
    let cancelled = || job.cancel.load(Ordering::Relaxed);
    let listing = office::list_zip(&job.file, &limits, &cancelled).map_err(convert::reason)?;
    for entry in listing.entries {
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        out.push(Item::Entry(convert::entry(entry)));
    }
    Ok(Summary::default())
}

fn read_pdf(setup: &Setup, job: &Job, out: &mut Out) -> Result<Summary, Failure> {
    let options = pdf::Options {
        ocr: setup.ocr.clone().map(convert::ocr),
        picture: job.kind == Kind::Picture,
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
            out.push(Item::Text(Part {
                place: Place::Page {
                    number: page.number,
                    confidence: match page.source {
                        pdf::Source::Text => None,
                        pdf::Source::Ocr { confidence } => Some(confidence),
                    },
                    problem: page.problem.map(convert::problem),
                },
                text: page.text,
            }));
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
    let name = format!("nearfold-extract-pdf{}", env::consts::EXE_SUFFIX);
    let this = env::current_exe().map_err(|_| Failure::NotAvailable)?;
    let path = this.with_file_name(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(Failure::NotAvailable)
    }
}
