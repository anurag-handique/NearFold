//! The app's side: checks the model, starts the host, and gives up on it when it takes too long.

use crate::models::{Model, checked};
use crate::wire::{MOST_BYTES, Reply, Request, Setup, read_line, write_line};
use crate::{LONGEST_SECONDS, LONGEST_TEXT, SPEECH_FINDER};
use neofile_model_runner::Failure;
use neofile_model_runner::platform::{self, Process};
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(30);
/// Text for at most half a minute of speech, or about a second of sound.
const LONGEST_LINE: u64 = 1 << 20;

/// Both must be full paths.
#[derive(Clone)]
pub struct Programs {
    /// `neofile-speech-host`, which this crate builds.
    pub host: PathBuf,
    /// The folder with sherpa-onnx, ONNX Runtime and the speech finder, and nothing else.
    pub libraries: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// For opening the model, without the check of its files before it.
    pub start: Duration,
    /// The longest pause without any text.
    pub silence: Duration,
    pub memory_bytes: u64,
    pub threads: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(60),
            silence: Duration::from_secs(120),
            memory_bytes: 2 << 30,
            threads: 2,
        }
    }
}

/// One stretch of speech.
#[derive(Clone, PartialEq, Eq)]
pub struct Heard {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Leaves out what was said.
impl fmt::Debug for Heard {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Heard {}-{} ms, {} bytes",
            self.start_ms,
            self.end_ms,
            self.text.len()
        )
    }
}

/// What is said in a recording or a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    /// Empty if nobody speaks.
    pub heard: Vec<Heard>,
    /// False when some of the sound could not be read or it was too long.
    pub complete: bool,
}

/// Reads text aloud with one voice, in the same kind of process as [`Listener`]. Everything here blocks.
pub struct Talker(Listener);

impl Talker {
    /// `folder` holds the files of the voice and nothing else. Nothing is started or opened yet.
    pub fn new(programs: Programs, voice: &'static Model, folder: PathBuf, limits: Limits) -> Self {
        Self(Listener::new(programs, voice, folder, limits))
    }

    pub fn voice(&self) -> &'static Model {
        self.0.model
    }

    /// Opens the voice, so that the first words do not wait for that.
    pub fn start(&mut self, cancel: &AtomicBool) -> Result<(), Failure> {
        self.0.start(cancel)
    }

    /// `hear` gets the sound piece by piece while it is made: one channel with `rate` samples a second.
    /// Cancelling ends the process, so that the next text waits for the voice to be opened again.
    pub fn say(
        &mut self,
        text: &str,
        rate: u32,
        cancel: &AtomicBool,
        hear: &mut dyn FnMut(Vec<i16>),
    ) -> Result<(), Failure> {
        if text.len() > LONGEST_TEXT {
            return Err(Failure::TooLong);
        }
        self.0.start(cancel)?;
        let mut running = self.0.running.take().ok_or(Failure::NotAvailable)?;
        self.0.last_id += 1;
        let id = self.0.last_id;
        let request = Request::Speak {
            id,
            rate,
            text: text.to_owned(),
        };
        write_line(&mut running.input, &request).map_err(|_| Failure::Crashed)?;
        loop {
            match running.next(self.0.limits.silence, cancel)? {
                Reply::Sound { id: about, samples } if about == id => hear(samples),
                Reply::Done { id: about } if about == id => {
                    self.0.running = Some(running);
                    return Ok(());
                }
                _ => return Err(Failure::Crashed),
            }
        }
    }
}

/// Runs one model. Everything here blocks, so call it from a background thread. The process is kept for the
/// next recording and ended by drop.
pub struct Listener {
    programs: Programs,
    model: &'static Model,
    folder: PathBuf,
    limits: Limits,
    running: Option<Running>,
    last_id: u64,
}

struct Running {
    // Ended before the files are let go.
    process: Process,
    input: File,
    replies: Receiver<Reply>,
    _files: Vec<File>,
}

impl Listener {
    /// `folder` holds the files of the model and nothing else. Nothing is started or opened yet.
    pub fn new(programs: Programs, model: &'static Model, folder: PathBuf, limits: Limits) -> Self {
        Self {
            programs,
            model,
            folder,
            limits,
            running: None,
            last_id: 0,
        }
    }

    pub fn model(&self) -> &'static Model {
        self.model
    }

    /// Checks the files and opens the model, so that the first recording does not wait for that.
    pub fn start(&mut self, cancel: &AtomicBool) -> Result<(), Failure> {
        if let Some(running) = &mut self.running
            && !running.process.has_ended()
        {
            return Ok(());
        }
        self.running = None;
        self.running = Some(self.begin(cancel)?);
        Ok(())
    }

    fn begin(&self, cancel: &AtomicBool) -> Result<Running, Failure> {
        let Programs { host, libraries } = &self.programs;
        let finder = libraries.join(SPEECH_FINDER);
        if !host.is_absolute() || !libraries.is_absolute() || !finder.is_file() {
            return Err(Failure::NotAvailable);
        }
        let files = self
            .model
            .files
            .iter()
            .map(|file| checked(&self.folder.join(file.name), file, cancel))
            .collect::<Result<Vec<_>, _>>()?;
        // The folder of the second path, and the third path, become readable for the host.
        let started = platform::start(host, &finder, &self.folder, self.limits.memory_bytes)?;
        let (give, replies) = sync_channel(16);
        let mut output = BufReader::new(started.output);
        thread::spawn(move || {
            while let Some(reply) = read_line(&mut output, LONGEST_LINE) {
                if give.send(reply).is_err() {
                    break;
                }
            }
        });
        let text = |path: &PathBuf| path.to_str().map(str::to_owned);
        let setup = Setup {
            libraries: text(libraries).ok_or(Failure::NotAvailable)?,
            model: text(&self.folder).ok_or(Failure::NotAvailable)?,
            kind: self.model.kind,
            files: self.model.files.iter().map(|f| f.name.into()).collect(),
            threads: self.limits.threads,
            memory_bytes: self.limits.memory_bytes,
        };
        let mut running = Running {
            process: started.process,
            input: started.input,
            replies,
            _files: files,
        };
        write_line(&mut running.input, &Request::Setup(setup)).map_err(|_| Failure::Crashed)?;
        match running.next(self.limits.start, cancel)? {
            Reply::Ready => Ok(running),
            Reply::NotReady(failure) => Err(failure),
            _ => Err(Failure::Crashed),
        }
    }

    /// What is said in a recording of one channel, of at most [`LONGEST_SECONDS`]. Nothing if nobody speaks.
    pub fn hear(
        &mut self,
        rate: u32,
        samples: &[i16],
        cancel: &AtomicBool,
    ) -> Result<Vec<Heard>, Failure> {
        if samples.len() > LONGEST_SECONDS * rate as usize {
            return Err(Failure::TooLong);
        }
        self.start(cancel)?;
        // Taken out, so that it is ended rather than used again if anything goes wrong.
        let mut running = self.running.take().ok_or(Failure::NotAvailable)?;
        self.last_id += 1;
        let id = self.last_id;
        let bytes: Vec<u8> = samples.iter().flat_map(|one| one.to_le_bytes()).collect();
        let request = Request::Hear {
            id,
            rate,
            count: samples.len(),
        };
        write_line(&mut running.input, &request)
            .and_then(|()| running.input.write_all(&bytes))
            .map_err(|_| Failure::Crashed)?;
        let mut heard = Vec::new();
        loop {
            // Cancelling ends the process. Opening the model again takes a second.
            match running.next(self.limits.silence, cancel)? {
                Reply::Heard {
                    id: about,
                    start_ms,
                    end_ms,
                    text,
                } if about == id && start_ms <= end_ms => heard.push(Heard {
                    start_ms,
                    end_ms,
                    text,
                }),
                Reply::Done { id: about } if about == id => {
                    self.running = Some(running);
                    return Ok(heard);
                }
                Reply::Failed { id: about, failure } if about == id => return Err(failure),
                // It makes no sense, so nothing else it says can be trusted either.
                _ => return Err(Failure::Crashed),
            }
        }
    }
}

impl Listener {
    /// What is said in a recording or a video of `size` bytes, or `None` if it has no sound that can be read.
    /// `tell` gets how much was heard, and how long the file claims to be. This can take many minutes.
    pub fn transcribe(
        &mut self,
        file: &mut (impl Read + Seek),
        size: u64,
        cancel: &AtomicBool,
        tell: &mut dyn FnMut(Duration, Option<Duration>),
    ) -> Result<Option<Transcript>, Failure> {
        self.start(cancel)?;
        let mut running = self.running.take().ok_or(Failure::NotAvailable)?;
        self.last_id += 1;
        let id = self.last_id;
        write_line(&mut running.input, &Request::Transcribe { id, size })
            .map_err(|_| Failure::Crashed)?;
        let mut heard: Vec<Heard> = Vec::new();
        loop {
            match running.next(self.limits.silence, cancel)? {
                Reply::Want {
                    id: about,
                    at,
                    count,
                } if about == id && at <= size && count <= MOST_BYTES => {
                    let mut bytes = Vec::new();
                    // Less than asked for tells the host that there is no more.
                    if file.seek(SeekFrom::Start(at)).is_ok() {
                        let _ = file.take(count as u64).read_to_end(&mut bytes);
                    }
                    let answer = Request::Bytes { count: bytes.len() };
                    write_line(&mut running.input, &answer)
                        .and_then(|()| running.input.write_all(&bytes))
                        .map_err(|_| Failure::Crashed)?;
                }
                Reply::Heard {
                    id: about,
                    start_ms,
                    end_ms,
                    text,
                } if about == id
                    && start_ms <= end_ms
                    && heard.last().is_none_or(|last| last.start_ms <= start_ms) =>
                {
                    heard.push(Heard {
                        start_ms,
                        end_ms,
                        text,
                    });
                }
                Reply::Progress {
                    id: about,
                    done_ms,
                    total_ms,
                } if about == id => tell(
                    Duration::from_millis(done_ms),
                    total_ms.map(Duration::from_millis),
                ),
                Reply::Transcribed {
                    id: about,
                    complete,
                } if about == id => {
                    self.running = Some(running);
                    return Ok(Some(Transcript { heard, complete }));
                }
                Reply::NoSound { id: about } if about == id => {
                    self.running = Some(running);
                    return Ok(None);
                }
                _ => return Err(Failure::Crashed),
            }
        }
    }
}

impl Running {
    fn next(&self, wait: Duration, cancel: &AtomicBool) -> Result<Reply, Failure> {
        let end = Instant::now() + wait;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Failure::TimedOut);
            }
            match self.replies.recv_timeout(left.min(TICK)) {
                Ok(reply) => return Ok(reply),
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Crashed),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}
