//! The app's side: starts the worker, checks what it says, enforces the limits and replaces it.

use crate::platform::{self, Pipe};
use nearfold_protocol::{
    Failure, Item, Kind, Limits, Ocr, Reply, Request, Setup, Summary, Task, VERSION, read_line,
    write_line,
};
use std::fs::File;
use std::io::{BufReader, Seek};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often a waiting caller looks at `cancel`.
const TICK: Duration = Duration::from_millis(50);
/// For a new worker to say that it is ready. Virus scanners can make this slow.
const START: Duration = Duration::from_secs(30);
/// The worker checks the time itself. Only one that does not is stopped from here, this much later.
const GRACE: Duration = Duration::from_secs(3);
/// To stop a document when asked. The PDF reader may need two seconds to stop Tesseract and tidy up.
const STOP: Duration = Duration::from_secs(4);
/// To end after its input was closed.
const GOODBYE: Duration = Duration::from_secs(1);

/// The usual names of the formats that `nearfold-media-info` recognises.
const MEDIA: [&str; 23] = [
    "mp3", "m4a", "m4b", "flac", "ogg", "oga", "opus", "wav", "aif", "aiff", "wma", "mka", "mp4",
    "m4v", "mov", "3gp", "mkv", "webm", "avi", "wmv", "ogv", "asf", "aifc",
];

/// The reader for a file, by its name only. `None` means that its text is not read, which includes
/// files that usually hold passwords or keys.
pub fn kind_of(name: &str) -> Option<Kind> {
    use nearfold_extract_office::Kind as Office;
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    let is = |known: &str| extension.is_some_and(|found| found.eq_ignore_ascii_case(known));
    if ["jpg", "jpeg", "png"].into_iter().any(is) {
        return Some(Kind::Picture);
    }
    if MEDIA.into_iter().any(is) {
        return Some(Kind::Media);
    }
    match extension {
        Some(extension) if extension.eq_ignore_ascii_case("pdf") => return Some(Kind::Pdf),
        Some(extension) if extension.eq_ignore_ascii_case("zip") => return Some(Kind::Zip),
        _ => {}
    }
    Some(match Office::from_name(name)? {
        Office::Text => Kind::Text,
        Office::Markdown => Kind::Markdown,
        Office::Csv => Kind::Csv,
        Office::Code => Kind::Code,
        Office::Word => Kind::Word,
        Office::Excel => Kind::Excel,
        Office::PowerPoint => Kind::PowerPoint,
    })
}

/// The reader that lists what is inside an archive, by its name only. A RAR is never read for its text, so
/// [`kind_of`] says nothing about it.
pub fn archive_kind(name: &str) -> Option<Kind> {
    let (_, extension) = name.rsplit_once('.')?;
    [("zip", Kind::Zip), ("rar", Kind::Rar)]
        .into_iter()
        .find_map(|(known, kind)| extension.eq_ignore_ascii_case(known).then_some(kind))
}

/// Reads one document at a time in its own worker process. For more at once, make more of these.
///
/// The process is started by the first document, kept for the following ones and ended on drop.
pub struct Extractor {
    program: PathBuf,
    setup: Setup,
    /// A worker that is waiting for a document.
    idle: Option<Running>,
    next_id: u64,
}

impl Extractor {
    /// `program` is the full path of `nearfold-extract-worker`. The PDF reader, `nearfold-extract-pdf`,
    /// must be in the same folder, and Tesseract in it or below. Nothing is started yet.
    pub fn new(program: PathBuf, limits: Limits, ocr: Option<Ocr>) -> Self {
        let setup = Setup {
            version: VERSION,
            limits,
            ocr,
        };
        Self {
            program,
            setup,
            idle: None,
            next_id: 1,
        }
    }

    /// The process that is waiting for the next document, if there is one.
    pub fn process_id(&self) -> Option<u32> {
        self.idle.as_ref().map(|running| running.child.id())
    }

    /// Reads `file` and hands over each item as it arrives. Blocks until done, so call it from a
    /// background thread.
    ///
    /// The caller opens the file for reading only, after its own checks (approved folder, no link, not
    /// cloud-only), and leaves it alone until this returns. The worker cannot write to it in any case.
    /// It is told the kind and never the name. `on_item` should be quick: the
    /// worker waits for it, and its own clock keeps running.
    ///
    /// After an error, what was handed over is an unfinished part of the document. The error says
    /// nothing about the next document, except [`Failure::NotAvailable`].
    pub fn extract(
        &mut self,
        file: &File,
        kind: Kind,
        cancel: &AtomicBool,
        on_item: impl FnMut(Item),
    ) -> Result<Summary, Failure> {
        self.run(file, &Task::Read(kind), cancel, on_item)
    }

    /// The same for any [`Task`].
    pub fn run(
        &mut self,
        file: &File,
        task: &Task,
        cancel: &AtomicBool,
        mut on_item: impl FnMut(Item),
    ) -> Result<Summary, Failure> {
        let metadata = file.metadata().map_err(|_| Failure::Unreadable)?;
        if !metadata.is_file() {
            return Err(Failure::Unreadable);
        }
        // The only file the worker gets. Its name stays here, and nothing logs it.
        let file = &platform::read_only(file).map_err(|_| Failure::Unreadable)?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            // Taken out, so that it is ended rather than reused if anything goes wrong, even a panic
            // in `on_item`.
            let (mut running, reused) = match self.idle.take() {
                Some(running) => (running, true),
                None => (self.start(cancel)?, false),
            };
            let id = self.next_id;
            self.next_id += 1;
            match self.read(&mut running, id, file, task, cancel, &mut on_item) {
                // It ended while it was waiting, so this document is not the cause and nothing of it
                // was handed over.
                End::NeverStarted if reused => {}
                End::NeverStarted => return Err(Failure::NotAvailable),
                End::Broken(failure) => return Err(failure),
                End::Finished(result) => {
                    // After a mistake of ours the worker may not be sound, so it is not kept.
                    if result != Err(Failure::Internal) {
                        self.idle = Some(running);
                    }
                    return result;
                }
            }
        }
    }

    fn start(&self, cancel: &AtomicBool) -> Result<Running, Failure> {
        // Never searched for in other folders.
        if !self.program.is_absolute() {
            return Err(Failure::NotAvailable);
        }
        let mut command = Command::new(&self.program);
        command
            .stdout(Stdio::piped())
            // An engine's error text could quote the document, so nobody reads it.
            .stderr(Stdio::null());
        platform::hide_window(&mut command);
        let (mut child, pipe) = platform::start(&mut command).map_err(|_| Failure::NotAvailable)?;
        // Ends the process if it is dropped from here on.
        let stdout = child.stdout.take();
        let (give, replies) = sync_channel(2);
        let mut running = Running {
            child,
            pipe: Some(pipe),
            replies,
        };
        let mut stdout = BufReader::new(stdout.ok_or(Failure::NotAvailable)?);
        // The worker sends about 64 KB at a time, or one page. JSON makes a byte six at worst.
        let longest = (self.setup.limits.pdf.page_text_bytes as u64)
            .saturating_add(512 << 10)
            .saturating_mul(6);
        thread::spawn(move || {
            while let Some(reply) = read_line(&mut stdout, longest) {
                if give.send(reply).is_err() {
                    break;
                }
            }
        });
        if !running.send(&Request::Setup(Box::new(self.setup.clone()))) {
            return Err(Failure::NotAvailable);
        }
        match running.next(Instant::now() + START, Some(cancel)) {
            Next::Reply(Reply::Ready) => Ok(running),
            Next::Cancelled => Err(Failure::Cancelled),
            _ => Err(Failure::NotAvailable),
        }
    }

    fn read(
        &self,
        running: &mut Running,
        id: u64,
        file: &File,
        task: &Task,
        cancel: &AtomicBool,
        on_item: &mut impl FnMut(Item),
    ) -> End {
        let limits = &self.setup.limits;
        let time = match task {
            Task::Read(Kind::Pdf | Kind::Picture) => limits.pdf.total_time,
            Task::Read(_) | Task::Tables(_) => limits.time,
            Task::ZipDocuments => limits.zip_time,
            Task::ZipItems { .. } => limits.unpack_time,
        };
        let mut file = file;
        if file.rewind().is_err() {
            return End::Finished(Err(Failure::Unreadable));
        }
        if !running.send_file(id, task, file) {
            return End::NeverStarted;
        }
        let mut end = Instant::now() + time + GRACE;
        let mut started = false;
        // Why the worker was asked to stop. Until it has, what it still sends is thrown away.
        let mut stopping = None;
        let mut allowance = Allowance::new(limits, task);
        loop {
            let listen = stopping.is_none().then_some(cancel);
            let reply = match running.next(end, listen) {
                Next::Reply(reply) => reply,
                Next::Ended if !started => return End::NeverStarted,
                Next::Ended => return End::Broken(stopping.unwrap_or(Failure::Crashed)),
                Next::Late if stopping.is_some() => {
                    return End::Broken(stopping.unwrap_or(Failure::TimedOut));
                }
                stop @ (Next::Late | Next::Cancelled) => {
                    stopping = Some(match stop {
                        Next::Cancelled => Failure::Cancelled,
                        _ => Failure::TimedOut,
                    });
                    // Asked first, so that the PDF reader can delete its temporary files. When this
                    // fails the worker has ended, which the next round finds out.
                    running.send(&Request::Cancel { id });
                    end = Instant::now() + STOP;
                    continue;
                }
            };
            match reply {
                Reply::Started { id: about } if about == id && !started => started = true,
                Reply::Items { id: about, items } if about == id && started => {
                    if stopping.is_some() {
                        continue;
                    }
                    let received = Instant::now();
                    for item in items {
                        if !allowance.permits(&item) {
                            return End::Broken(Failure::Crashed);
                        }
                        on_item(item);
                    }
                    // Time that the caller takes is not the document's.
                    end += received.elapsed();
                }
                Reply::Done { id: about, summary } if about == id && started => {
                    return End::Finished(stopping.map_or(Ok(summary), Err));
                }
                Reply::Failed { id: about, failure } if about == id && started => {
                    return End::Finished(Err(stopping.unwrap_or(failure)));
                }
                // It makes no sense, so nothing else it says can be trusted either.
                _ => return End::Broken(stopping.unwrap_or(Failure::Crashed)),
            }
        }
    }
}

enum End {
    /// The worker is waiting for the next document.
    Finished(Result<Summary, Failure>),
    /// The worker has ended, or must not be used again.
    Broken(Failure),
    /// The worker ended before it looked at the document.
    NeverStarted,
}

/// The worker keeps to the limits itself. This holds even if a document has taken it over.
struct Allowance {
    text_bytes: usize,
    /// Other items: ZIP entries, descriptions and empty pages.
    others: usize,
    cells: usize,
    /// Unpacked from a ZIP.
    bytes: u64,
}

impl Allowance {
    fn new(limits: &Limits, task: &Task) -> Self {
        Self {
            text_bytes: limits.output_bytes,
            others: limits.zip_entries.max(limits.pdf.pages as usize),
            cells: limits.cells,
            bytes: match task {
                Task::ZipItems { bytes, .. } => *bytes,
                _ => 0,
            },
        }
    }

    fn permits(&mut self, item: &Item) -> bool {
        match item {
            Item::Text(part) if !part.text.is_empty() => {
                take(&mut self.text_bytes, part.text.len())
            }
            Item::Rows(rows) => {
                let (cells, bytes) = rows.size();
                take(&mut self.cells, cells) && take(&mut self.text_bytes, bytes)
            }
            Item::Bytes { bytes, .. } => take(&mut self.bytes, bytes.0.len() as u64),
            Item::Text(_)
            | Item::Entry(_)
            | Item::Media(_)
            | Item::Inside(_)
            | Item::Table(_)
            | Item::ItemEnd { .. } => take(&mut self.others, 1),
        }
    }
}

/// Takes `cost` from what is `left`, if that is enough.
fn take<T: Copy + PartialOrd + std::ops::SubAssign>(left: &mut T, cost: T) -> bool {
    let enough = cost <= *left;
    if enough {
        *left -= cost;
    }
    enough
}

enum Next {
    Reply(Reply),
    Late,
    Cancelled,
    /// The worker has ended or sent something that is not a message.
    Ended,
}

/// One worker process. Dropping it ends the process.
struct Running {
    child: Child,
    /// The worker ends when this closes.
    pipe: Option<Pipe>,
    replies: Receiver<Reply>,
}

impl Running {
    fn send(&mut self, request: &Request) -> bool {
        let mut line = Vec::new();
        write_line(&mut line, request).is_ok()
            && self
                .pipe
                .as_mut()
                .is_some_and(|pipe| pipe.send(&line).is_ok())
    }

    fn send_file(&mut self, id: u64, task: &Task, file: &File) -> bool {
        let line = |file| {
            let mut line = Vec::new();
            let task = task.clone();
            write_line(&mut line, &Request::Extract { id, task, file }).map(|()| line)
        };
        self.pipe
            .as_mut()
            .is_some_and(|pipe| pipe.send_file(&self.child, file, line).is_ok())
    }

    fn next(&self, end: Instant, cancel: Option<&AtomicBool>) -> Next {
        loop {
            if cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed)) {
                return Next::Cancelled;
            }
            // Looked at first, so that a worker cannot go on for ever by never pausing.
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Next::Late;
            }
            match self.replies.recv_timeout(left.min(TICK)) {
                Ok(reply) => return Next::Reply(reply),
                Err(RecvTimeoutError::Disconnected) => return Next::Ended,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // The PDF reader and Tesseract also end by themselves when the worker is gone.
        self.pipe = None;
        let end = Instant::now() + GOODBYE;
        loop {
            match self.child.try_wait() {
                Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(2)),
                Ok(None) => break,
                Ok(Some(_)) | Err(_) => return,
            }
        }
        let _ = self.child.kill();
        // A process that waits for a broken disk or network drive can outlive even this for a while.
        // Do not wait with it.
        let end = Instant::now() + GOODBYE;
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
            thread::sleep(Duration::from_millis(2));
        }
    }
}
