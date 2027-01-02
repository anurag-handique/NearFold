//! The caller's side: starts workers, checks what they say, and enforces the limits.

use crate::platform;
use crate::scratch::Scratch;
use crate::wire::{Reply, Request};
use crate::{Failure, Options, Page, Problem, Source};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// A file that stops this many workers is given up.
const MAX_STOPS: u32 = 5;
/// How often a waiting caller looks at `cancel`.
const TICK: Duration = Duration::from_millis(50);
/// Time for a worker to stop Tesseract and end by itself.
const GOODBYE: Duration = Duration::from_secs(2);

/// Reads `file` with the worker program at `worker` and hands over each page as it is ready.
/// Returns the number of pages. Blocks until done, so call it from a background thread.
pub fn extract(
    worker: &Path,
    file: &File,
    options: &Options,
    cancel: &AtomicBool,
    on_page: impl FnMut(Page),
) -> Result<u32, Failure> {
    let metadata = file.metadata().map_err(|_| Failure::Unreadable)?;
    if !metadata.is_file() {
        return Err(Failure::Unreadable);
    }
    let size = metadata.len();
    read(worker, &Input::File(file, size), options, cancel, on_page)
}

/// The same for a document that is in memory, such as one from a ZIP file.
pub fn extract_bytes(
    worker: &Path,
    bytes: Vec<u8>,
    options: &Options,
    cancel: &AtomicBool,
    on_page: impl FnMut(Page),
) -> Result<u32, Failure> {
    read(
        worker,
        &Input::Bytes(bytes.into()),
        options,
        cancel,
        on_page,
    )
}

enum Input<'a> {
    File(&'a File, u64),
    Bytes(Arc<Vec<u8>>),
}

impl Input<'_> {
    fn size(&self) -> u64 {
        match self {
            Self::File(_, size) => *size,
            Self::Bytes(bytes) => bytes.len() as u64,
        }
    }

    /// From its start, for a thread of its own.
    fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
        match self {
            Self::File(file, _) => {
                let mut file = *file;
                file.rewind()?;
                Ok(Box::new(file.try_clone()?))
            }
            Self::Bytes(bytes) => Ok(Box::new(Cursor::new(Shared(Arc::clone(bytes))))),
        }
    }
}

struct Shared(Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

fn read(
    worker: &Path,
    input: &Input<'_>,
    options: &Options,
    cancel: &AtomicBool,
    mut on_page: impl FnMut(Page),
) -> Result<u32, Failure> {
    let limits = &options.limits;
    let valid = worker.is_absolute()
        && limits.ocr_time < limits.page_time
        && options.ocr.as_ref().is_none_or(|ocr| ocr.is_valid(worker));
    if !valid {
        return Err(Failure::NotAvailable);
    }
    if input.size() > limits.file_bytes {
        return Err(Failure::TooLarge);
    }

    // Dropped after the workers, so nothing uses it any more when it is deleted.
    let scratch = match &options.ocr {
        Some(ocr) => Some(Scratch::new(&ocr.temporary).map_err(|_| Failure::NotAvailable)?),
        None => None,
    };
    let end = Instant::now() + limits.total_time;
    let mut pages = None;
    let mut next = 1;
    let mut stops = 0;
    loop {
        let request = Request {
            bytes: input.size(),
            picture: options.picture,
            tables: options.tables,
            small_picture: options.small_picture,
            first_page: next,
            ocr: options.ocr.clone(),
            scratch: scratch.as_ref().map(|scratch| scratch.path().to_owned()),
            limits: *limits,
        };
        if let Some(scratch) = &scratch {
            // A worker that was asked to stop has deleted it.
            scratch.renew().map_err(|_| Failure::NotAvailable)?;
        }
        let mut running = Running::start(worker, input, &request)?;
        let problem = loop {
            let page_end = Instant::now() + limits.page_time;
            match running.next(page_end.min(end), cancel) {
                Next::Reply(Reply::Opened(count)) if pages.is_none_or(|known| known == count) => {
                    pages = Some(count);
                }
                Next::Reply(Reply::Part(page))
                    if page.number == next && pages.is_some_and(|count| next <= count) =>
                {
                    next += 1;
                    on_page(page);
                }
                Next::Reply(Reply::Done) if pages.is_some_and(|count| next > count) => {
                    return Ok(next - 1);
                }
                Next::Reply(Reply::Failed(failure)) => return Err(failure),
                Next::Cancelled => return Err(Failure::Cancelled),
                Next::Late if Instant::now() >= end => return Err(Failure::TimeLimit),
                Next::Late => break Problem::TimeLimit,
                // It ended, or it said something that makes no sense here.
                Next::Ended | Next::Reply(_) => break Problem::Crashed,
            }
        };
        if running.stop() == Sent::FileFailed {
            return Err(Failure::Unreadable);
        }

        // The worker stopped on page `next`. Report that page and carry on after it.
        let stopped = match problem {
            Problem::TimeLimit => Failure::TimeLimit,
            _ => Failure::Crashed,
        };
        stops += 1;
        let Some(count) = pages.filter(|&count| next <= count && stops <= MAX_STOPS) else {
            return Err(stopped);
        };
        on_page(Page {
            number: next,
            text: String::new(),
            source: Source::Text,
            problem: Some(problem),
            tables: Vec::new(),
            small: None,
        });
        next += 1;
        if next > count {
            return Ok(count);
        }
        if next > limits.pages {
            return Err(Failure::TooManyPages);
        }
    }
}

enum Next {
    Reply(Reply),
    Late,
    Cancelled,
    Ended,
}

#[derive(PartialEq, Eq)]
enum Sent {
    /// The worker has the file, or closed the pipe itself.
    Yes,
    /// The file became shorter or unreadable while it was sent.
    FileFailed,
}

/// One worker process. Dropping it ends the process.
struct Running {
    child: Child,
    /// Sends the file, then gives back the pipe, which has to stay open until the end.
    sender: Option<JoinHandle<(Sent, Option<ChildStdin>)>>,
    replies: Receiver<Reply>,
}

impl Running {
    fn start(worker: &Path, input: &Input<'_>, request: &Request) -> Result<Self, Failure> {
        let file = input.reader().map_err(|_| Failure::Unreadable)?;
        let mut line = serde_json::to_vec(request).map_err(|_| Failure::NotAvailable)?;
        line.push(b'\n');

        let mut command = Command::new(worker);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // An engine's error text could quote the document, so nobody reads it.
            .stderr(Stdio::null());
        platform::hide_window(&mut command);
        let mut child = command.spawn().map_err(|_| Failure::NotAvailable)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::NotAvailable);
        };

        let bytes = request.bytes;
        let sender = thread::spawn(move || send(file, stdin, &line, bytes));
        // A page is escaped in JSON, at worst six bytes for one.
        let longest = request.limits.page_text_bytes as u64 * 6 + 4096;
        // Pages wait here when the caller is slow, so few may.
        let (give, replies) = sync_channel(2);
        thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            while let Some(reply) = read_reply(&mut stdout, longest) {
                if give.send(reply).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            sender: Some(sender),
            replies,
        })
    }

    fn next(&self, end: Instant, cancel: &AtomicBool) -> Next {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Next::Cancelled;
            }
            let left = end.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left.min(TICK)) {
                Ok(reply) => return Next::Reply(reply),
                Err(RecvTimeoutError::Disconnected) => return Next::Ended,
                Err(RecvTimeoutError::Timeout) if left.is_zero() => return Next::Late,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Closing the pipe asks the worker to end, which also stops its Tesseract. It is killed when it
    /// does not answer, or has not even read the whole file yet.
    fn stop(&mut self) -> Sent {
        let Some(sender) = self.sender.take() else {
            return Sent::Yes;
        };
        let mut sent = None;
        if sender.is_finished() {
            sent = sender.join().ok().map(|(sent, _pipe)| sent);
            let end = Instant::now() + GOODBYE;
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = self.child.kill();
        } else {
            let _ = self.child.kill();
            // The pipe is broken now, so this ends as soon as the next write fails.
            sent = sent.or_else(|| sender.join().ok().map(|(sent, _pipe)| sent));
        }
        let _ = self.child.wait();
        sent.unwrap_or(Sent::Yes)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

fn send(
    file: Box<dyn Read + Send>,
    mut pipe: ChildStdin,
    request: &[u8],
    bytes: u64,
) -> (Sent, Option<ChildStdin>) {
    let mut file = file.take(bytes);
    let mut buffer = vec![0; 256 * 1024];
    if pipe.write_all(request).is_err() {
        return (Sent::Yes, Some(pipe));
    }
    let mut left = bytes;
    while left > 0 {
        match file.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            // Closing the pipe tells the worker not to wait for the rest.
            Ok(0) | Err(_) => return (Sent::FileFailed, None),
            Ok(count) => {
                if pipe.write_all(&buffer[..count]).is_err() {
                    return (Sent::Yes, Some(pipe));
                }
                left -= count as u64;
            }
        }
    }
    let _ = pipe.flush();
    (Sent::Yes, Some(pipe))
}

fn read_reply(stdout: &mut BufReader<ChildStdout>, longest: u64) -> Option<Reply> {
    let mut line = Vec::new();
    stdout.take(longest).read_until(b'\n', &mut line).ok()?;
    serde_json::from_slice(&line).ok()
}
