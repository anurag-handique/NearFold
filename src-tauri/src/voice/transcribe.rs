//! Writes down what is said in recordings and videos (DOC-11). The person asks for each file. They wait in a row and
//! are done one after the other in the background, by a program of their own, so that talking still works
//! meanwhile. The program is locked down and gets bytes, never a name or a path.

use super::{Voice, lock, not_understood, unavailable};
use nearfold_core::{Error, ErrorCode, Recording, Result, Spoken};
use nearfold_speech::{Failure, Listener, MODELS, Model};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// Files that can wait at once.
const MOST: usize = 200;
/// Results that are kept for the window to tell about.
const TOLD: usize = 20;

/// The index, or a stand-in for it in tests.
pub trait Files: Send + Sync {
    fn open(&self, id: i64) -> Result<Recording>;
    fn store(&self, id: i64, from: &Recording, spoken: &[Spoken], complete: bool) -> Result<usize>;
}

#[derive(Default)]
pub struct Transcriber(Mutex<State>);

#[derive(Default)]
struct State {
    waiting: VecDeque<Job>,
    now: Option<Now>,
    ended: VecDeque<Ended>,
    last: u64,
}

#[derive(Clone)]
struct Job {
    file: i64,
    name: String,
    model: &'static Model,
}

struct Now {
    job: Job,
    done_ms: u64,
    total_ms: Option<u64>,
    cancel: Arc<AtomicBool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcribing {
    now: Option<NowView>,
    waiting: Vec<Waiting>,
    /// The last ones, the newest at the end.
    ended: Vec<Ended>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NowView {
    file_id: i64,
    name: String,
    done_ms: u64,
    /// What the file claims.
    total_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Waiting {
    file_id: i64,
    name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    /// Counted from 1 since the app was opened.
    number: u64,
    file_id: i64,
    name: String,
    /// Why there is no transcript, in words for the person.
    problem: Option<String>,
    /// Some of the sound could not be read, or it was longer than ten hours.
    partial: bool,
}

impl Voice {
    /// Puts a file at the end of the row. The person has chosen the language that is spoken in it.
    pub fn transcribe(
        &self,
        files: Arc<dyn Files>,
        id: i64,
        name: String,
        language: &str,
    ) -> Result<()> {
        let inner = self.inner()?;
        let model = MODELS
            .iter()
            .find(|model| model.language == language && inner.is_here(model))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::NotFound,
                    "Download the speech model for this language in Settings first.",
                )
            })?;
        // Says at once when the file cannot be opened.
        drop(files.open(id)?);
        let mut state = lock(&inner.transcriber.0);
        let busy = |state: &State| {
            state.now.as_ref().is_some_and(|now| now.job.file == id)
                || state.waiting.iter().any(|job| job.file == id)
        };
        if busy(&state) {
            return Err(unavailable("This file is already being transcribed."));
        }
        if state.waiting.len() >= MOST {
            return Err(unavailable("Too many files are waiting. Try again later."));
        }
        let job = Job {
            file: id,
            name,
            model,
        };
        let starts = state.now.is_none() && state.waiting.is_empty();
        state.waiting.push_back(job);
        if starts {
            // Taken here, so that a second request does not start a second thread.
            next(&mut state);
            let inner = Arc::clone(inner);
            thread::spawn(move || run(&inner, &*files));
        }
        Ok(())
    }

    pub fn transcribing(&self) -> Option<Transcribing> {
        let state = lock(&self.0.as_ref()?.transcriber.0);
        Some(Transcribing {
            now: state.now.as_ref().map(|now| NowView {
                file_id: now.job.file,
                name: now.job.name.clone(),
                done_ms: now.done_ms,
                total_ms: now.total_ms,
            }),
            waiting: state
                .waiting
                .iter()
                .map(|job| Waiting {
                    file_id: job.file,
                    name: job.name.clone(),
                })
                .collect(),
            ended: state.ended.iter().cloned().collect(),
        })
    }

    /// Stops one file, or takes it out of the row. A transcript from before stays.
    pub fn cancel_transcript(&self, id: i64) -> Result<()> {
        let mut state = lock(&self.inner()?.transcriber.0);
        state.waiting.retain(|job| job.file != id);
        if let Some(now) = state.now.as_ref().filter(|now| now.job.file == id) {
            now.cancel.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl Transcriber {
    /// Whether a model is needed for the files in the row.
    pub fn needs(&self, model: &Model) -> bool {
        let state = lock(&self.0);
        state.now.as_ref().is_some_and(|now| now.job.model == model)
            || state.waiting.iter().any(|job| job.model == model)
    }
}

/// Makes the next file the one that is worked on.
fn next(state: &mut State) -> Option<(Job, Arc<AtomicBool>)> {
    state.now = state.waiting.pop_front().map(|job| Now {
        job,
        done_ms: 0,
        total_ms: None,
        cancel: Arc::default(),
    });
    state
        .now
        .as_ref()
        .map(|now| (now.job.clone(), Arc::clone(&now.cancel)))
}

fn run(inner: &super::Inner, files: &dyn Files) {
    let state = &inner.transcriber.0;
    let mut listener: Option<Listener> = None;
    let mut turn = lock(state)
        .now
        .as_ref()
        .map(|now| (now.job.clone(), Arc::clone(&now.cancel)));
    while let Some((job, cancel)) = turn {
        listener.take_if(|listener| listener.model() != job.model);
        let listener = listener.get_or_insert_with(|| inner.listener(job.model));
        let result = write_down(listener, files, &job, &cancel, &mut |done, total| {
            if let Some(now) = &mut lock(state).now {
                (now.done_ms, now.total_ms) = (done, total);
            }
        });
        let mut state = lock(state);
        // Stopping is what the person wanted, so there is nothing to tell.
        if !cancel.load(Ordering::Relaxed) {
            state.last += 1;
            let ended = Ended {
                number: state.last,
                file_id: job.file,
                name: job.name,
                partial: result.as_ref().is_ok_and(|complete| !complete),
                problem: result.err().map(|error| error.message),
            };
            state.ended.push_back(ended);
            if state.ended.len() > TOLD {
                state.ended.pop_front();
            }
        }
        turn = next(&mut state);
    }
}

/// Returns whether all of it was heard.
fn write_down(
    listener: &mut Listener,
    files: &dyn Files,
    job: &Job,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(u64, Option<u64>),
) -> Result<bool> {
    let mut recording = files.open(job.file)?;
    let size = recording.size;
    let found = listener
        .transcribe(&mut recording.file, size, cancel, &mut |done, total| {
            let ms =
                |time: std::time::Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
            tell(ms(done), total.map(ms));
        })
        .map_err(|failure| match failure {
            // The usual words for it are about the microphone.
            Failure::TimedOut | Failure::Crashed => {
                unavailable("The speech program stopped while it read this file.")
            }
            other => not_understood(other),
        })?
        .ok_or_else(|| unavailable("It has no sound that Nearfold can read."))?;
    let spoken: Vec<Spoken> = found
        .heard
        .into_iter()
        .map(|one| Spoken {
            start_ms: one.start_ms,
            end_ms: one.end_ms,
            text: one.text,
        })
        .collect();
    if !spoken
        .iter()
        .any(|one| one.text.contains(char::is_alphanumeric))
    {
        return Err(unavailable("No speech was found in it."));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(unavailable("Stopped."));
    }
    files.store(job.file, &recording, &spoken, found.complete)?;
    Ok(found.complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nearfold_core::{DocumentReader, Engine, Parts, Passage, SearchQuery, SystemFolders};
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    struct Recordings;

    impl DocumentReader for Recordings {
        fn version(&self, _name: &str) -> i64 {
            1
        }
        fn reads(&self, _name: &str) -> bool {
            true
        }
        fn is_recording(&self, name: &str) -> bool {
            !name.ends_with(".txt")
        }
        fn read(
            &self,
            _file: &File,
            _name: &str,
            _languages: &[String],
            _cancel: &AtomicBool,
            _sink: &mut dyn FnMut(Passage),
        ) -> std::result::Result<bool, &'static str> {
            Ok(true)
        }
    }

    impl Files for Engine {
        fn open(&self, id: i64) -> Result<Recording> {
            self.open_recording(id)
        }
        fn store(
            &self,
            id: i64,
            from: &Recording,
            spoken: &[Spoken],
            complete: bool,
        ) -> Result<usize> {
            self.store_transcript(id, from, spoken, complete)
        }
    }

    fn wait(what: &str, mut ready: impl FnMut() -> bool) {
        let begin = Instant::now();
        while !ready() {
            assert!(begin.elapsed() < Duration::from_secs(120), "{what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// With the real programs and model, as docs/HANDOVER.md says. Skipped without them.
    #[test]
    fn recordings_are_written_down_one_after_the_other() {
        let set = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let (Some(libraries), Some(models), Some(sounds)) = (
            set("NEARFOLD_SPEECH"),
            set("NEARFOLD_SPEECH_MODELS"),
            set("NEARFOLD_SPEECH_SOUNDS"),
        ) else {
            println!("skipped: NEARFOLD_SPEECH is not set");
            return;
        };
        let host = std::env::current_exe().unwrap();
        let host = host
            .ancestors()
            .map(|folder| folder.join(super::super::host_name()))
            .find(|host| host.is_file())
            .expect("build nearfold-speech first");
        let temp = tempfile::tempdir().unwrap();
        let programs = nearfold_speech::Programs { host, libraries };
        let voice = Voice(Some(super::super::Inner::new(programs, models)));
        let files = temp.path().join("files");
        fs::create_dir(&files).unwrap();
        fs::copy(sounds.join("en.wav"), files.join("one.wav")).unwrap();
        fs::copy(sounds.join("en.wav"), files.join("two.wav")).unwrap();
        fs::write(files.join("noise.mp3"), b"nothing to hear".repeat(4000)).unwrap();
        fs::write(files.join("letter.txt"), "no sound").unwrap();
        let engine = Arc::new(open(temp.path()));
        let find = |name: &str| {
            let query = SearchQuery {
                text: name.into(),
                ..Default::default()
            };
            let found = engine.with(|index| index.search_files(&query)).unwrap();
            found.items[0].id
        };
        let root = engine.with(|index| index.add_root(&files)).unwrap();
        engine.with(|index| index.start_scan(root.id)).unwrap();
        wait("the scan", || {
            let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
            let all = SearchQuery::default();
            let found = engine.with(|index| index.count_files(&all)).unwrap();
            found == 4 && jobs.items.iter().all(|job| job.finished_ms.is_some())
        });
        let (one, two, noise) = (find("one.wav"), find("two.wav"), find("noise.mp3"));
        let ask = |id, language: &str| {
            voice.transcribe(
                Arc::clone(&engine) as Arc<dyn Files>,
                id,
                format!("{id}"),
                language,
            )
        };
        assert_eq!(ask(one, "fr").unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(
            ask(find("letter.txt"), "en").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        ask(noise, "en").unwrap();
        ask(one, "en").unwrap();
        ask(two, "en").unwrap();
        assert!(ask(one, "en").is_err());
        // The model is needed now, and this one leaves the row before its turn.
        assert!(voice.remove("whisper-base-en").is_err());
        voice.cancel_transcript(two).unwrap();
        wait("the transcripts", || {
            voice.transcribing().unwrap().now.is_none()
        });
        let state = voice.transcribing().unwrap();
        assert_eq!(state.ended.len(), 2);
        assert!(
            state.ended[0]
                .problem
                .as_deref()
                .unwrap()
                .contains("no sound")
        );
        assert_eq!(
            (state.ended[1].file_id, &state.ended[1].problem),
            (one, &None)
        );
        let said = fs::read_to_string(sounds.join("en.txt")).unwrap();
        let word = said
            .split_whitespace()
            .max_by_key(|word| word.len())
            .unwrap()
            .trim_matches(|sign: char| !sign.is_alphanumeric())
            .to_owned();
        let query = SearchQuery {
            text: word,
            ..Default::default()
        };
        let hits = engine.with(|index| index.search_contents(&query)).unwrap();
        assert_eq!(hits.items.len(), 1);
        assert_eq!(hits.items[0].place.kind, nearfold_core::PlaceKind::Time);
        assert!(files.join("one.wav").is_file());
    }

    fn open(temp: &Path) -> Engine {
        let parts = Parts {
            reader: Some(Arc::new(Recordings)),
            ..Parts::default()
        };
        Engine::open_with(&temp.join("data"), SystemFolders::default(), parts).unwrap()
    }
}
