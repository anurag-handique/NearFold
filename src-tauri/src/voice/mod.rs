//! Requests by voice (VOI-01 to VOI-05). The microphone is open only while the person holds the key or has
//! pressed the button. The sound stays in memory, is turned into text by a model on this PC in a separate,
//! locked-down process, and is then forgotten. The text goes to the window, which treats it like typed text.
//! Nothing here is offered when the programs for it are not next to the app.

mod aloud;
mod devices;
mod microphone;
mod speaker;
mod transcribe;

pub use devices::{Devices, all as all_devices};
use microphone::{Problem, Recording, Sound};
use neofile_core::{Error, ErrorCode, Result};
use neofile_model_download as download;
use neofile_speech::{
    Failure, Limits, Listener, MODELS, Model, ModelFile, Programs, SPEECH_FINDER, Talker, VOICES,
};
use serde::Serialize;
use speaker::Speaker;
use std::collections::BTreeMap;
use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};
use transcribe::Transcriber;
pub use transcribe::{Files, Transcribing};

/// Longer requests are cut here, so that a key that hangs does not listen for ever.
const LONGEST_SECONDS: usize = 60;
/// Shorter than this, it was a slip of the finger.
const SHORTEST_MS: usize = 300;
/// The model takes up to 600 MB of memory, so it is ended when nobody has spoken for this long.
const KEEP: Duration = Duration::from_secs(3 * 60);
/// Kept free on the disk.
const RESERVE: u64 = 1 << 30;

/// `None` inside when this version comes without the programs for voice.
pub struct Voice(Option<Arc<Inner>>);

struct Inner {
    programs: Programs,
    /// One folder for each model, and one for files that are not complete.
    folder: PathBuf,
    speaker: Speaker,
    /// The name of the speaker that the person chose.
    output: Mutex<String>,
    recording: Mutex<Option<Recording>>,
    /// The words so far, and after how many samples. With silence since, they are the whole request.
    heard: Mutex<Option<(usize, String)>>,
    seat: Mutex<Option<(Listener, Instant)>>,
    /// The voice that was used last, and when.
    talker: Mutex<Option<(Talker, Instant)>>,
    /// Stops what is read aloud.
    quiet: Mutex<Arc<AtomicBool>>,
    /// Stops the text that is being made.
    cancel: Mutex<Arc<AtomicBool>>,
    adding: Mutex<Adding>,
    transcriber: Transcriber,
}

#[derive(Default)]
struct Adding {
    /// The oldest first. At most one for each model.
    jobs: Vec<Job>,
    /// Why a download did not work. At most one for each model, until it is tried again.
    problems: Vec<(&'static Model, String)>,
}

struct Job {
    model: &'static Model,
    /// The one of its files that is fetched now.
    file: &'static str,
    done: u64,
    cancel: Arc<AtomicBool>,
}

impl Adding {
    fn has(&self, model: &Model) -> bool {
        self.jobs.iter().any(|job| job.model == model)
    }

    /// Bytes that the running downloads still have to write.
    fn to_come(&self) -> u64 {
        let left = |job: &Job| job.model.size().saturating_sub(job.done);
        self.jobs.iter().map(left).sum()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    /// What listens.
    models: Vec<VoiceModel>,
    /// What reads aloud.
    voices: Vec<VoiceModel>,
    /// What is being downloaded now, the oldest first.
    adding: Vec<AddingView>,
    /// Why downloads did not work.
    problems: Vec<ProblemView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceModel {
    id: &'static str,
    name: &'static str,
    language: &'static str,
    maker: &'static str,
    licence: &'static str,
    size: u64,
    here: bool,
    /// Bytes of an earlier download that stopped before the end.
    partial: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AddingView {
    id: &'static str,
    name: &'static str,
    file: &'static str,
    done: u64,
    total: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProblemView {
    id: &'static str,
    name: &'static str,
    text: String,
}

/// What was said.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Said {
    text: String,
    /// The words of it to search for, without such as "show me the".
    words: String,
    /// The answer, when it was a question about Neofile itself.
    pub about: Option<String>,
}

impl Said {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Leaves out what was said.
impl std::fmt::Debug for Said {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Said {} bytes", self.text.len())
    }
}

fn host_name() -> String {
    format!("neofile-speech-host{EXE_SUFFIX}")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unavailable(message: &str) -> Error {
    Error::new(ErrorCode::Unavailable, message)
}

fn listed(id: &str) -> Result<&'static Model> {
    MODELS
        .iter()
        .chain(VOICES)
        .find(|model| model.id == id)
        .ok_or_else(|| Error::new(ErrorCode::NotFound, "Neofile does not know this model."))
}

fn no_sound(problem: Problem) -> Error {
    unavailable(match problem {
        Problem::Missing => "No microphone was found. Connect one and try again.",
        Problem::NotAllowed if cfg!(windows) => {
            "Windows does not let apps use the microphone. Allow it in Windows Settings, under Privacy and security, Microphone."
        }
        Problem::NotAllowed => "This PC does not let Neofile use the microphone.",
        Problem::NotWorking => "The microphone does not work now. Another app may be using it.",
    })
}

fn not_understood(failure: Failure) -> Error {
    match failure {
        Failure::Cancelled => Error::new(ErrorCode::Unavailable, "Stopped."),
        Failure::ModelUnreadable | Failure::NotTrusted | Failure::ModelChanged => unavailable(
            "The speech model is damaged or was changed. Remove it in Settings and download it again.",
        ),
        Failure::NotConfined => unavailable(
            "The speech program could not be locked down on this PC, so it was not started.",
        ),
        _ => unavailable("The speech program stopped. Try again."),
    }
}

impl Voice {
    /// The programs are next to the app or in `resources`, and never searched for anywhere else.
    pub fn beside(app: Option<&Path>, resources: Option<&Path>, data: &Path) -> Self {
        let found = app.and_then(|app| {
            let host = app.with_file_name(host_name());
            let libraries = [app.parent(), resources]
                .into_iter()
                .flatten()
                .map(|folder| folder.join("speech"))
                .find(|folder| folder.join(SPEECH_FINDER).is_file())?;
            host.is_file().then_some(Programs { host, libraries })
        });
        Self(found.map(|programs| Inner::new(programs, data.join("speech-models"))))
    }

    fn inner(&self) -> Result<&Arc<Inner>> {
        self.0.as_ref().ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                "This version of Neofile comes without voice.",
            )
        })
    }

    /// `None` when this version comes without voice, so that nothing about it is offered.
    pub fn status(&self) -> Option<VoiceStatus> {
        self.0.as_ref().map(|inner| inner.status())
    }

    /// Opens the microphone, and the model while the person speaks.
    pub fn listen(&self, settings: &BTreeMap<&'static str, String>) -> Result<()> {
        let inner = self.inner()?;
        let model = inner.model_for(settings)?;
        aloud::be_quiet(inner);
        let mut recording = lock(&inner.recording);
        // Closed before it is opened anew.
        *recording = None;
        *lock(&inner.heard) = None;
        *recording = Some(
            Recording::start(
                LONGEST_SECONDS,
                settings
                    .get("voice.microphone")
                    .map_or("system", String::as_str),
            )
            .map_err(no_sound)?,
        );
        drop(recording);
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *lock(&inner.cancel), Arc::clone(&cancel))
            .store(true, Ordering::Relaxed);
        if settings
            .get("voice.read")
            .is_some_and(|value| value == "on")
        {
            aloud::prepare(inner, model.language);
        }
        let inner = Arc::clone(inner);
        thread::spawn(move || {
            // A failure is told when the text is asked for.
            let _ = inner.with(model, |listener| listener.start(&cancel));
        });
        Ok(())
    }

    /// Closes the microphone and returns what was said. Blocks while the model works.
    pub fn finish(&self, settings: &BTreeMap<&'static str, String>) -> Result<Said> {
        let inner = self.inner()?;
        let model = inner.model_for(settings)?;
        let recording = lock(&inner.recording).take();
        let recording =
            recording.ok_or_else(|| Error::new(ErrorCode::Unavailable, "Nobody was listening."))?;
        let sound = recording.finish();
        // Transcribing it all again would only add a wait.
        if let Some((samples, text)) = lock(&inner.heard).take()
            && !text.is_empty()
            && microphone::is_quiet_after(&sound.samples, samples)
        {
            return said(&text);
        }
        inner.understand(model, &sound)
    }

    /// What was said up to now, to show while the person still speaks. Empty when there is nothing to show yet.
    pub fn so_far(&self, settings: &BTreeMap<&'static str, String>) -> Result<String> {
        let inner = self.inner()?;
        let model = inner.model_for(settings)?;
        let sound = lock(&inner.recording).as_ref().map(Recording::so_far);
        let Some(sound) = sound else {
            return Ok(String::new());
        };
        if sound.samples.len() * 1000 < SHORTEST_MS * sound.rate.max(1) as usize {
            return Ok(String::new());
        }
        let text = inner.words_of(model, &sound)?;
        *lock(&inner.heard) = Some((sound.samples.len(), text.clone()));
        Ok(text)
    }

    /// How loud it is now, from 0 to 100. Nothing when the microphone is closed.
    pub fn level(&self) -> u8 {
        let inner = self.0.as_ref();
        inner.map_or(0, |inner| {
            lock(&inner.recording).as_ref().map_or(0, Recording::level)
        })
    }

    /// Closes the microphone and forgets what was said. Also stops the work on it, and reading aloud.
    pub fn cancel(&self) {
        if let Some(inner) = &self.0 {
            lock(&inner.recording).take();
            lock(&inner.cancel).store(true, Ordering::Relaxed);
            aloud::be_quiet(inner);
        }
    }

    pub fn say(&self, text: &str) -> Result<()> {
        aloud::say(self.inner()?, text);
        Ok(())
    }

    /// Lets go of everything when voice is switched off.
    pub fn follow(&self, settings: &BTreeMap<&'static str, String>) {
        if let (Some(inner), Some(name)) = (&self.0, settings.get("voice.speaker")) {
            lock(&inner.output).clone_from(name);
        }
        if settings.get("voice.on").is_none_or(|value| value != "on") {
            self.cancel();
            if let Some(inner) = self.0.clone() {
                // It may still be busy for a moment.
                thread::spawn(move || {
                    lock(&inner.seat).take();
                    lock(&inner.talker).take();
                });
            }
        }
    }

    /// Downloads one model of the list in the background, or goes on with a stopped download. Only the person
    /// starts this, and several can run at the same time. `elsewhere` is what other downloads of the app still
    /// have to write.
    pub fn download(&self, id: &str, elsewhere: u64) -> Result<()> {
        let inner = self.inner()?;
        let model = listed(id)?;
        fs::create_dir_all(&inner.folder)
            .map_err(|_| unavailable("The model could not be written to this PC."))?;
        let free = neofile_hardware::disk(&inner.folder).free;
        let mut adding = lock(&inner.adding);
        if adding.has(model) {
            return Err(unavailable("This model is being downloaded already."));
        }
        let done = inner.partial(model);
        let needed = model.size() - done + adding.to_come() + elsewhere + RESERVE;
        if free.is_some_and(|free| free < needed) {
            return Err(unavailable("There is not enough free disk space."));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        adding.problems.retain(|(other, _)| *other != model);
        adding.jobs.push(Job {
            model,
            file: model.files.first().map_or("", |file| file.name),
            done,
            cancel: Arc::clone(&cancel),
        });
        drop(adding);
        let inner = Arc::clone(inner);
        thread::spawn(move || {
            let result = inner.fetch(model, &cancel);
            let mut adding = lock(&inner.adding);
            adding.jobs.retain(|job| job.model != model);
            let problem = result.err().map(|error| (model, error.message));
            adding.problems.extend(problem);
        });
        Ok(())
    }

    /// Stops one of them. What it has so far is kept.
    pub fn cancel_download(&self, id: &str) -> Result<()> {
        let model = listed(id)?;
        for job in &lock(&self.inner()?.adding).jobs {
            if job.model == model {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    /// Bytes that downloads still have to write.
    pub fn to_come(&self) -> u64 {
        let inner = self.0.as_ref();
        inner.map_or(0, |inner| lock(&inner.adding).to_come())
    }

    /// Deletes Neofile's copy of a model, or what a stopped download left.
    pub fn remove(&self, id: &str) -> Result<()> {
        let inner = self.inner()?;
        let model = listed(id)?;
        let mut adding = lock(&inner.adding);
        if adding.has(model) {
            return Err(unavailable("Stop the download first."));
        }
        if inner.transcriber.needs(model) {
            return Err(unavailable(
                "A recording is being transcribed with this model. Stop that first.",
            ));
        }
        adding.problems.retain(|(other, _)| *other != model);
        self.cancel();
        // The program keeps the files open.
        lock(&inner.seat).take_if(|(listener, _)| listener.model() == model);
        lock(&inner.talker).take_if(|(talker, _)| talker.voice() == model);
        let mut done = Ok(());
        for file in model.files {
            for path in [inner.path(model, file), inner.part(file)] {
                match fs::remove_file(path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        done = Err(unavailable("The model could not be deleted."));
                    }
                    _ => {}
                }
            }
        }
        let _ = fs::remove_dir(inner.folder.join(model.id));
        done
    }
}

impl Inner {
    fn new(programs: Programs, folder: PathBuf) -> Arc<Self> {
        let inner = Arc::new(Self {
            programs,
            folder,
            speaker: Speaker::new(),
            output: Mutex::new("system".to_owned()),
            recording: Mutex::default(),
            heard: Mutex::default(),
            seat: Mutex::default(),
            talker: Mutex::default(),
            quiet: Mutex::default(),
            cancel: Mutex::default(),
            adding: Mutex::default(),
            transcriber: Transcriber::default(),
        });
        let weak = Arc::downgrade(&inner);
        thread::spawn(move || end_unused(&weak));
        inner
    }

    fn path(&self, model: &Model, file: &ModelFile) -> PathBuf {
        self.folder.join(model.id).join(file.name)
    }

    fn part(&self, file: &ModelFile) -> PathBuf {
        self.folder.join("downloads").join(file.sha256)
    }

    /// The size alone. The contents are checked each time before a model is opened.
    fn has(&self, model: &Model, file: &ModelFile) -> bool {
        let found = fs::symlink_metadata(self.path(model, file));
        found.is_ok_and(|found| found.is_file() && found.len() == file.size)
    }

    fn is_here(&self, model: &Model) -> bool {
        model.files.iter().all(|file| self.has(model, file))
    }

    fn partial(&self, model: &Model) -> u64 {
        let files = model.files.iter();
        files
            .map(|file| {
                if self.has(model, file) {
                    return file.size;
                }
                fs::symlink_metadata(self.part(file)).map_or(0, |found| found.len().min(file.size))
            })
            .sum()
    }

    fn status(&self) -> VoiceStatus {
        let adding = lock(&self.adding);
        let view = |model: &'static Model| {
            let here = self.is_here(model);
            VoiceModel {
                id: model.id,
                name: model.name,
                language: model.language,
                maker: model.maker,
                licence: model.licence,
                size: model.size(),
                here,
                partial: if here { 0 } else { self.partial(model) },
            }
        };
        VoiceStatus {
            models: MODELS.iter().map(view).collect(),
            voices: VOICES.iter().map(view).collect(),
            adding: adding
                .jobs
                .iter()
                .map(|job| AddingView {
                    id: job.model.id,
                    name: job.model.name,
                    file: job.file,
                    done: job.done,
                    total: job.model.size(),
                })
                .collect(),
            problems: adding
                .problems
                .iter()
                .map(|(model, text)| ProblemView {
                    id: model.id,
                    name: model.name,
                    text: text.clone(),
                })
                .collect(),
        }
    }

    fn model_for(&self, settings: &BTreeMap<&'static str, String>) -> Result<&'static Model> {
        let setting = |key: &str| settings.get(key).map_or("", String::as_str);
        if setting("voice.on") != "on" {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "Switch on voice in Settings first.",
            ));
        }
        MODELS
            .iter()
            .find(|model| model.language == setting("voice.language") && self.is_here(model))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::NotFound,
                    "Download the speech model for this language in Settings first.",
                )
            })
    }

    /// Not started yet.
    fn listener(&self, model: &'static Model) -> Listener {
        let folder = self.folder.join(model.id);
        Listener::new(self.programs.clone(), model, folder, limits())
    }

    /// Gives the running voice, or starts another one.
    fn talk<T>(
        &self,
        voice: &'static Model,
        work: impl FnOnce(&mut Talker) -> std::result::Result<T, Failure>,
    ) -> std::result::Result<T, Failure> {
        let mut seat = lock(&self.talker);
        seat.take_if(|(talker, _)| talker.voice() != voice);
        let (talker, used) = seat.get_or_insert_with(|| {
            let folder = self.folder.join(voice.id);
            let talker = Talker::new(self.programs.clone(), voice, folder, limits());
            (talker, Instant::now())
        });
        let result = work(talker);
        *used = Instant::now();
        result
    }

    /// Gives the running model, or starts another one.
    fn with<T>(
        &self,
        model: &'static Model,
        work: impl FnOnce(&mut Listener) -> std::result::Result<T, Failure>,
    ) -> std::result::Result<T, Failure> {
        let mut seat = lock(&self.seat);
        seat.take_if(|(listener, _)| listener.model() != model);
        let (listener, used) = seat.get_or_insert_with(|| (self.listener(model), Instant::now()));
        let result = work(listener);
        *used = Instant::now();
        result
    }

    fn understand(&self, model: &'static Model, sound: &Sound) -> Result<Said> {
        if sound.samples.len() * 1000 < SHORTEST_MS * sound.rate.max(1) as usize {
            return Err(unavailable(
                "That was too short. Hold the key while you speak.",
            ));
        }
        said(&self.words_of(model, sound)?)
    }

    fn words_of(&self, model: &'static Model, sound: &Sound) -> Result<String> {
        let cancel = Arc::clone(&lock(&self.cancel));
        let heard = self
            .with(model, |listener| {
                listener.hear(sound.rate, &sound.samples, &cancel)
            })
            .map_err(not_understood)?;
        let parts: Vec<&str> = heard.iter().map(|part| part.text.as_str()).collect();
        Ok(neofile_core::typed_name(&neofile_core::file_words(
            &without_noises(&parts.join(" ")),
        )))
    }

    /// Asks the site for what is missing, and puts each file in its place after it was checked.
    fn fetch(&self, model: &'static Model, cancel: &AtomicBool) -> Result<()> {
        let not_written = |_| unavailable("The model could not be written to this PC.");
        fs::create_dir_all(self.folder.join("downloads")).map_err(not_written)?;
        fs::create_dir_all(self.folder.join(model.id)).map_err(not_written)?;
        let mut before = 0;
        for file in model.files {
            if !self.has(model, file) {
                let source = download::source(file.sha256)
                    .ok_or_else(|| unavailable("Neofile cannot download this file."))?;
                let part = self.part(file);
                let cancelled = || cancel.load(Ordering::Relaxed);
                let fetched = download::fetch(&source, &part, file.size, &cancelled, &mut |done| {
                    let mut adding = lock(&self.adding);
                    if let Some(job) = adding.jobs.iter_mut().find(|job| job.model == model) {
                        (job.file, job.done) = (file.name, before + done);
                    }
                });
                match fetched {
                    Ok(()) => {}
                    Err(download::Error::Cancelled) => return Ok(()),
                    Err(download::Error::Offline) => {
                        return Err(unavailable(
                            "The download stopped. Check the connection, then press Resume.",
                        ));
                    }
                    Err(download::Error::Refused) => {
                        return Err(unavailable(
                            "The site did not send the file. Try again later.",
                        ));
                    }
                    Err(download::Error::Disk) => {
                        return Err(unavailable("The model could not be written to this PC."));
                    }
                }
                match neofile_speech::checked(&part, file, cancel) {
                    Ok(_) => {}
                    Err(Failure::Cancelled) => return Ok(()),
                    Err(_) => {
                        // Going on with wrong bytes would never end well.
                        let _ = fs::remove_file(&part);
                        return Err(unavailable(
                            "The file that arrived is not the tested one, so it was deleted.",
                        ));
                    }
                }
                fs::rename(&part, self.path(model, file)).map_err(not_written)?;
            }
            before += file.size;
        }
        Ok(())
    }
}

fn limits() -> Limits {
    let threads = thread::available_parallelism().map_or(2, |count| count.get() / 2);
    Limits {
        threads: threads.clamp(2, 4) as u32,
        ..Limits::default()
    }
}

/// Leaves out what the model writes for sounds that are not speech, such as "(static)" or "[BLANK_AUDIO]".
fn without_noises(text: &str) -> String {
    let mut open = 0_usize;
    let kept: String = text
        .chars()
        .filter(|&one| match one {
            '(' | '[' => {
                open += 1;
                false
            }
            ')' | ']' => {
                open = open.saturating_sub(1);
                false
            }
            _ => open == 0,
        })
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn said(text: &str) -> Result<Said> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !text.contains(char::is_alphanumeric) {
        return Err(unavailable(
            "Nothing was understood. Try again a little closer to the microphone.",
        ));
    }
    // The longest request that the window takes.
    let text: String = text.chars().take(1000).collect();
    let words = neofile_assistant::search_words(&text).join(" ");
    Ok(Said {
        words: if words.is_empty() {
            text.clone()
        } else {
            words
        },
        text,
        about: None,
    })
}

fn end_unused(inner: &Weak<Inner>) {
    loop {
        thread::sleep(Duration::from_secs(20));
        let Some(inner) = inner.upgrade() else { return };
        // In use when it cannot be locked.
        if let Ok(mut seat) = inner.seat.try_lock() {
            seat.take_if(|(_, used)| used.elapsed() > KEEP);
        }
        if let Ok(mut seat) = inner.talker.try_lock() {
            seat.take_if(|(_, used)| used.elapsed() > KEEP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(values: &[(&'static str, &str)]) -> BTreeMap<&'static str, String> {
        values
            .iter()
            .map(|(key, value)| (*key, (*value).to_owned()))
            .collect()
    }

    #[test]
    fn noises_are_not_words() {
        assert_eq!(without_noises("(static)"), "");
        assert_eq!(without_noises(" [BLANK_AUDIO] (music playing)"), "");
        assert_eq!(without_noises("find (coughs) the lease"), "find the lease");
    }

    /// A version with voice, whose programs do nothing.
    fn with_voice(folder: &Path) -> Voice {
        fs::create_dir_all(folder.join("speech")).unwrap();
        fs::write(folder.join("speech").join(SPEECH_FINDER), "x").unwrap();
        fs::write(folder.join(format!("neofile-speech-host{EXE_SUFFIX}")), "x").unwrap();
        Voice::beside(Some(&folder.join("neofile")), None, &folder.join("data"))
    }

    #[test]
    fn nothing_is_offered_without_the_programs() {
        let folder = tempfile::tempdir().unwrap();
        let voice = Voice::beside(Some(&folder.path().join("neofile")), None, folder.path());
        assert!(voice.status().is_none());
        let on = settings(&[("voice.on", "on"), ("voice.language", "en")]);
        assert_eq!(voice.listen(&on).unwrap_err().code, ErrorCode::NotFound);
        assert!(voice.say("hello").is_err());
        voice.cancel();
        voice.follow(&settings(&[]));
        assert!(!folder.path().join("speech-models").exists());
    }

    #[test]
    fn the_microphone_stays_closed_until_voice_is_on_and_has_a_model() {
        let folder = tempfile::tempdir().unwrap();
        let voice = with_voice(folder.path());
        let status = voice.status().unwrap();
        assert!(
            status
                .models
                .iter()
                .chain(&status.voices)
                .all(|model| !model.here && model.partial == 0)
        );
        let off = settings(&[("voice.on", "off"), ("voice.language", "en")]);
        assert_eq!(voice.listen(&off).unwrap_err().code, ErrorCode::NotAllowed);
        let on = settings(&[("voice.on", "on"), ("voice.language", "hi")]);
        assert_eq!(voice.listen(&on).unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(voice.finish(&on).unwrap_err().code, ErrorCode::NotFound);
        assert!(lock(&voice.0.as_ref().unwrap().recording).is_none());
    }

    #[test]
    fn a_model_of_the_wrong_kind_is_refused_and_can_be_removed() {
        let folder = tempfile::tempdir().unwrap();
        let voice = with_voice(folder.path());
        let inner = voice.0.as_ref().unwrap();
        let model = listed("indicconformer-hi").unwrap();
        let to = inner.folder.join(model.id);
        fs::create_dir_all(&to).unwrap();
        for file in model.files {
            let made = fs::File::create(to.join(file.name)).unwrap();
            // Right in size only, and without taking space.
            made.set_len(file.size).unwrap();
        }
        assert!(inner.is_here(model));
        let second = Sound {
            rate: 16_000,
            samples: vec![0; 16_000],
        };
        let refused = inner.understand(model, &second).unwrap_err();
        assert!(refused.message.contains("damaged"), "{refused:?}");
        let short = Sound {
            rate: 16_000,
            samples: vec![0; 100],
        };
        assert!(
            inner
                .understand(model, &short)
                .unwrap_err()
                .message
                .contains("short")
        );
        assert!(inner.understand(model, &Sound::default()).is_err());
        voice.remove(model.id).unwrap();
        assert!(!inner.is_here(model) && !to.exists());
        voice.remove(model.id).unwrap();
        assert!(voice.remove("../data").is_err());
    }

    #[test]
    fn several_downloads_run_side_by_side_and_each_is_stopped_alone() {
        let folder = tempfile::tempdir().unwrap();
        let voice = with_voice(folder.path());
        let inner = voice.0.as_ref().unwrap();
        let [one, other] = MODELS else {
            panic!("the list has two models")
        };
        let cancels = [one, other].map(|model| {
            let cancel = Arc::new(AtomicBool::new(false));
            lock(&inner.adding).jobs.push(Job {
                model,
                file: model.files[0].name,
                done: 10,
                cancel: Arc::clone(&cancel),
            });
            cancel
        });
        assert_eq!(voice.to_come(), one.size() + other.size() - 20);
        assert_eq!(voice.status().unwrap().adding.len(), 2);
        voice.cancel_download(other.id).unwrap();
        assert!(!cancels[0].load(Ordering::Relaxed) && cancels[1].load(Ordering::Relaxed));
        assert!(voice.download(one.id, 0).is_err() && voice.remove(one.id).is_err());
        assert!(voice.cancel_download("../data").is_err());
    }

    #[test]
    fn what_was_said_becomes_a_request_and_words_to_search_for() {
        let one = said(" Show me the  invoices from 2025. ").unwrap();
        assert_eq!(one.text, "Show me the invoices from 2025.");
        assert!(one.words.contains("invoices") && one.words.contains("2025"));
        assert!(!one.words.contains("the"));
        assert_eq!(said("the").unwrap().words, "the");
        assert!(said(" . ").is_err());
        assert!(said("").is_err());
        assert_eq!(said(&"क".repeat(5000)).unwrap().text.chars().count(), 1000);
        assert_eq!(format!("{one:?}"), "Said 31 bytes");
    }

    /// Every file can be downloaded, from one fixed version of it.
    #[test]
    fn every_model_has_an_address() {
        for file in MODELS.iter().chain(VOICES).flat_map(|model| model.files) {
            assert!(download::source(file.sha256).is_some());
        }
    }
}
