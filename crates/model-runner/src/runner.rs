//! The app's side: starts the host, checks what it says, enforces the time limits and replaces it.

use crate::message::{Answer, Failure, Question, Reply, Request, Setup, read_line, write_line};
use crate::platform::{self, Process};
use crate::trusted::{Checked, TRUSTED, TrustedModel};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often a waiting caller looks at `cancel`.
const TICK: Duration = Duration::from_millis(50);
/// To stop an answer when asked. After that the process is ended.
const STOP: Duration = Duration::from_secs(5);
/// The longest line from the host. Text comes in pieces of a few bytes.
const LONGEST_LINE: u64 = 8 << 20;
/// No sensible token is longer than this, so a longer answer means that something is wrong.
const BYTES_PER_TOKEN: usize = 1024;

/// Both must be full paths.
#[derive(Clone)]
pub struct Programs {
    /// `nearfold-model-host`, which this crate builds.
    pub host: PathBuf,
    /// `llama-server` of build [`OLDEST_BUILD`](crate::OLDEST_BUILD) or later. The process may read
    /// everything in its folder, so that folder must hold llama.cpp and nothing else.
    pub server: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// For opening the model, without the check of the file before it.
    pub start: Duration,
    /// For one answer.
    pub answer: Duration,
    /// The longest pause without any sign of progress.
    pub silence: Duration,
    /// Memory for llama-server besides the model file itself, which the system can drop and read
    /// again. On processors where llama.cpp rearranges the model, that copy counts too.
    pub memory_bytes: u64,
    pub threads: u32,
    /// Question and answer together.
    pub context_tokens: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(180),
            answer: Duration::from_secs(300),
            silence: Duration::from_secs(60),
            memory_bytes: 5 << 30,
            threads: 4,
            context_tokens: 4096,
        }
    }
}

/// Runs one model and answers one question at a time.
///
/// Everything here blocks, so call it from a background thread. The process is started by the first
/// question or by [`Runner::start`], kept for the next question and ended by [`Runner::stop`] or drop.
/// Until then llama-server keeps the last question in its memory, which makes a similar one faster.
pub struct Runner {
    programs: Programs,
    model: PathBuf,
    trusted: &'static [TrustedModel],
    limits: Limits,
    checked: Option<Checked>,
    /// A process that is waiting for a question.
    idle: Option<Running>,
    next_id: u64,
}

impl Runner {
    /// Nothing is started or opened yet.
    pub fn new(programs: Programs, model: PathBuf, limits: Limits) -> Self {
        Self {
            programs,
            model,
            trusted: TRUSTED,
            limits,
            checked: None,
            idle: None,
            next_id: 1,
        }
    }

    #[cfg(feature = "test-models")]
    #[doc(hidden)]
    pub fn with_test_models(mut self, trusted: &'static [TrustedModel]) -> Self {
        self.trusted = trusted;
        self
    }

    /// Checks the model file and opens it, so that the first question does not wait for that.
    pub fn start(&mut self, cancel: &AtomicBool) -> Result<(), Failure> {
        if !self.is_running() {
            self.idle = None;
            self.idle = Some(self.begin(cancel)?);
        }
        Ok(())
    }

    /// Ends the process and lets go of the model file.
    pub fn stop(&mut self) {
        self.idle = None;
        self.checked = None;
    }

    pub fn is_running(&mut self) -> bool {
        self.idle
            .as_mut()
            .is_some_and(|running| !running.process.has_ended())
    }

    /// Asks one question. `on_text` gets each piece of the answer as it arrives; it should be quick.
    ///
    /// After a failure, what was handed over is an unfinished answer. The question is not asked again,
    /// because it may be the cause. The next one starts a new process if this one had to be ended.
    pub fn ask(
        &mut self,
        question: &Question,
        cancel: &AtomicBool,
        mut on_text: impl FnMut(&str),
    ) -> Result<Answer, Failure> {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            // Taken out, so that it is ended rather than reused if anything goes wrong, even a panic
            // in `on_text`.
            let (mut running, reused) = match self.idle.take() {
                Some(running) => (running, true),
                None => (self.begin(cancel)?, false),
            };
            let id = self.next_id;
            self.next_id += 1;
            match self.read(&mut running, id, question, cancel, &mut on_text) {
                // It ended while it was waiting, so this question is not the cause.
                End::NeverStarted if reused => {}
                End::NeverStarted => return Err(Failure::Crashed),
                End::Broken(failure) => return Err(failure),
                End::Finished(result) => {
                    self.idle = Some(running);
                    return result;
                }
            }
        }
    }

    fn begin(&mut self, cancel: &AtomicBool) -> Result<Running, Failure> {
        if self.checked.as_ref().is_some_and(|c| !c.is_unchanged()) {
            self.checked = None;
        }
        if self.checked.is_none() {
            self.checked = Some(Checked::open(&self.model, self.trusted, cancel)?);
        }
        let checked = self.checked.as_ref().ok_or(Failure::ModelUnreadable)?;
        let Programs { host, server } = &self.programs;
        // Never searched for in other folders.
        if !host.is_absolute() || !server.is_absolute() || !server.is_file() {
            return Err(Failure::NotAvailable);
        }
        let started = platform::start(host, server, &checked.path, self.limits.memory_bytes)?;
        let (give, replies) = sync_channel(16);
        let mut stdout = BufReader::new(started.output);
        thread::spawn(move || {
            while let Some(reply) = read_line(&mut stdout, LONGEST_LINE) {
                if give.send(reply).is_err() {
                    break;
                }
            }
        });
        let text = |path: &PathBuf| path.to_str().map(str::to_owned);
        let setup = Setup {
            server: text(server).ok_or(Failure::NotAvailable)?,
            model: text(&checked.path).ok_or(Failure::ModelUnreadable)?,
            stamp: checked.stamp,
            folder: started.folder,
            memory_bytes: self.limits.memory_bytes,
            threads: self.limits.threads.max(1),
            context_tokens: self.limits.context_tokens,
        };
        // Ends the process if it is dropped from here on.
        let mut running = Running {
            process: started.process,
            input: started.input,
            replies,
        };
        if !running.send(&Request::Setup(setup)) {
            return Err(Failure::NotAvailable);
        }
        match running.next(Instant::now() + self.limits.start, Some(cancel)) {
            Next::Reply(Reply::Ready) => {}
            Next::Reply(Reply::NotReady(failure)) => return Err(failure),
            Next::Cancelled => return Err(Failure::Cancelled),
            Next::Late => return Err(Failure::TimedOut),
            _ => return Err(Failure::NotAvailable),
        }
        if !checked.is_unchanged() {
            self.checked = None;
            return Err(Failure::ModelChanged);
        }
        Ok(running)
    }

    fn read(
        &self,
        running: &mut Running,
        id: u64,
        question: &Question,
        cancel: &AtomicBool,
        on_text: &mut impl FnMut(&str),
    ) -> End {
        let question_line = Request::Ask {
            id,
            question: question.clone(),
        };
        if !running.send(&question_line) {
            return End::NeverStarted;
        }
        let mut end = Instant::now() + self.limits.answer;
        let mut quiet_until = Instant::now() + self.limits.silence;
        let mut started = false;
        // Why it was asked to stop. Until it has, what it still sends is thrown away.
        let mut stopping = None;
        let mut text = String::new();
        let longest = (question.max_tokens as usize).saturating_mul(BYTES_PER_TOKEN);
        loop {
            let listen = stopping.is_none().then_some(cancel);
            let reply = match running.next(end.min(quiet_until), listen) {
                Next::Reply(reply) => reply,
                Next::Ended if !started => return End::NeverStarted,
                Next::Ended => return End::Broken(stopping.unwrap_or(Failure::Crashed)),
                Next::Late if stopping.is_some() => {
                    return End::Broken(stopping.unwrap_or(Failure::TimedOut));
                }
                Next::Late if quiet_until < end => return End::Broken(Failure::Stalled),
                stop @ (Next::Late | Next::Cancelled) => {
                    stopping = Some(match stop {
                        Next::Cancelled => Failure::Cancelled,
                        _ => Failure::TimedOut,
                    });
                    // When this fails the process has ended, which the next round finds out.
                    running.send(&Request::Cancel { id });
                    end = Instant::now() + STOP;
                    quiet_until = end;
                    continue;
                }
            };
            if stopping.is_none() {
                quiet_until = Instant::now() + self.limits.silence;
            }
            match reply {
                Reply::Started { id: about } if about == id && !started => started = true,
                Reply::Working { id: about } if about == id && started => {}
                Reply::Text {
                    id: about,
                    text: new,
                } if about == id && started => {
                    if stopping.is_some() {
                        continue;
                    }
                    if text.len() + new.len() > longest {
                        return End::Broken(Failure::Crashed);
                    }
                    text.push_str(&new);
                    let received = Instant::now();
                    on_text(&new);
                    // Time that the caller takes is not the model's.
                    end += received.elapsed();
                    quiet_until += received.elapsed();
                }
                Reply::Done {
                    id: about,
                    complete,
                    question_tokens,
                    answer_tokens,
                } if about == id && started => {
                    let answer = Answer {
                        text,
                        complete,
                        question_tokens,
                        answer_tokens,
                    };
                    return End::Finished(stopping.map_or(Ok(answer), Err));
                }
                Reply::Failed { id: about, failure } if about == id && started => {
                    let failure = stopping.unwrap_or(failure);
                    return match failure {
                        Failure::Crashed => End::Broken(failure),
                        _ => End::Finished(Err(failure)),
                    };
                }
                // It makes no sense, so nothing else it says can be trusted either.
                _ => return End::Broken(stopping.unwrap_or(Failure::Crashed)),
            }
        }
    }
}

enum End {
    /// The process is waiting for the next question.
    Finished(Result<Answer, Failure>),
    /// The process has ended, or must not be used again.
    Broken(Failure),
    /// The process ended before it looked at the question.
    NeverStarted,
}

enum Next {
    Reply(Reply),
    Late,
    Cancelled,
    /// The host has ended or sent something that is not a message.
    Ended,
}

/// The host and the llama-server inside it. Dropping it ends both.
struct Running {
    process: Process,
    input: File,
    replies: Receiver<Reply>,
}

impl Running {
    fn send(&mut self, request: &Request) -> bool {
        write_line(&mut self.input, request).is_ok()
    }

    fn next(&self, end: Instant, cancel: Option<&AtomicBool>) -> Next {
        loop {
            if cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed)) {
                return Next::Cancelled;
            }
            // Looked at first, so that a process cannot go on for ever by never pausing.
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
