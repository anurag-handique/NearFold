//! Requests by voice. The window never gets the sound, only what was said.

use super::App;
use crate::ai::Ai;
use crate::voice::{Devices, Files, Said, Transcribing, Voice, VoiceStatus};
use neofile_core::{Error, ErrorCode, Recording, Result, Spoken};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, command};

type Held<'a> = State<'a, Arc<Voice>>;

/// Nothing when this version comes without voice.
#[command(async)]
pub fn get_voice(voice: Held<'_>) -> Option<VoiceStatus> {
    voice.status()
}

/// The names of the microphones and speakers, to choose one. Opens none of them.
#[command(async)]
pub fn get_devices() -> Devices {
    crate::voice::all_devices()
}

/// Opens the microphone. It closes by itself after a minute.
#[command(async)]
pub fn start_listening(app: State<'_, App>, voice: Held<'_>) -> Result<()> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    voice.listen(&settings)
}

/// How loud it is now, to draw it while the person speaks. One number, never the sound.
#[command(async)]
pub fn voice_level(voice: Held<'_>) -> u8 {
    voice.level()
}

/// What was said up to now, while the microphone stays open. Only the text, never the sound.
#[command(async)]
pub fn hear_so_far(app: State<'_, App>, voice: Held<'_>) -> Result<String> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    voice.so_far(&settings)
}

/// Closes the microphone and returns what was said.
#[command(async)]
pub fn finish_listening(
    app: State<'_, App>,
    voice: Held<'_>,
    ai: State<'_, Arc<Ai>>,
) -> Result<Said> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    let mut said = voice.finish(&settings)?;
    said.about = ai.about(said.text(), &settings);
    Ok(said)
}

/// Closes the microphone, forgets what was said, and stops reading aloud.
#[command(async)]
pub fn stop_voice(voice: Held<'_>) {
    voice.cancel();
}

/// Reads an answer aloud, if the person has switched that on.
#[command(async)]
pub fn read_aloud(app: State<'_, App>, voice: Held<'_>, text: String) -> Result<()> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    let is_on = |key: &str| settings.get(key).is_some_and(|value| value == "on");
    if !is_on("voice.on") || !is_on("voice.read") {
        return Err(Error::new(
            ErrorCode::NotAllowed,
            "Reading aloud is switched off.",
        ));
    }
    voice.say(&text)
}

/// Only the person starts this, for one model of the list.
#[command(async)]
pub fn download_voice_model(
    voice: Held<'_>,
    ai: State<'_, Arc<Ai>>,
    model_id: String,
) -> Result<()> {
    voice.download(&model_id, ai.to_come())
}

/// What has arrived is kept, to go on later.
#[command(async)]
pub fn cancel_voice_download(voice: Held<'_>, model_id: String) -> Result<()> {
    voice.cancel_download(&model_id)
}

/// Deletes Neofile's copy of the model, or what a stopped download left.
#[command(async)]
pub fn remove_voice_model(voice: Held<'_>, model_id: String, confirm: bool) -> Result<()> {
    if !confirm {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "Removing a model must be confirmed.",
        ));
    }
    voice.remove(&model_id)
}

struct Index(AppHandle);

impl Files for Index {
    fn open(&self, id: i64) -> Result<Recording> {
        self.0.state::<App>().engine()?.open_recording(id)
    }

    fn store(&self, id: i64, from: &Recording, spoken: &[Spoken], complete: bool) -> Result<usize> {
        let app = self.0.state::<App>();
        app.engine()?.store_transcript(id, from, spoken, complete)
    }
}

/// Writes down what is said in one recording or video, in the background. Others wait for their turn.
#[command(async)]
pub fn transcribe_file(
    handle: AppHandle,
    app: State<'_, App>,
    voice: Held<'_>,
    file_id: i64,
    language: String,
) -> Result<()> {
    let name = app
        .engine()?
        .with(|index| index.get_file(file_id))?
        .file
        .name;
    voice.transcribe(Arc::new(Index(handle)), file_id, name, &language)
}

/// Nothing when this version comes without voice.
#[command(async)]
pub fn get_transcribing(voice: Held<'_>) -> Option<Transcribing> {
    voice.transcribing()
}

/// A transcript from before stays.
#[command(async)]
pub fn cancel_transcript(voice: Held<'_>, file_id: i64) -> Result<()> {
    voice.cancel_transcript(file_id)
}
