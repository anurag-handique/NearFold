//! The parts of sherpa-onnx's C interface that are used. Loading a library and calling it needs unsafe code,
//! which is kept to this file. The shapes are those of `sherpa-onnx/c-api/c-api.h` in version 2.0.4 (Apache-2.0),
//! and another version is refused before any of them is used.
#![allow(unsafe_code)]

use crate::VERSION;
use crate::models::Kind;
use nearfold_model_runner::Failure;
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::zeroed;
use std::path::Path;
use std::sync::Arc;

type Text = *const c_char;
type Handle = *const c_void;

/// Pointers to texts that are left empty, for the kinds of models that are not used.
type Unused<const COUNT: usize> = [Text; COUNT];

#[repr(C)]
struct Whisper {
    encoder: Text,
    decoder: Text,
    language: Text,
    task: Text,
    tail_paddings: i32,
    token_timestamps: i32,
    segment_timestamps: i32,
}

#[repr(C)]
struct SenseVoice {
    texts: Unused<2>,
    number: i32,
}

#[repr(C)]
struct Canary {
    texts: Unused<4>,
    number: i32,
}

#[repr(C)]
struct FunAsr {
    texts: Unused<6>,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    language: Text,
    itn: i32,
    hotwords: Text,
}

#[repr(C)]
struct Qwen3 {
    texts: Unused<4>,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: f32,
    top_p: f32,
    seed: i32,
    hotwords: Text,
}

#[repr(C)]
struct Cohere {
    texts: Unused<3>,
    numbers: [i32; 2],
}

#[repr(C)]
struct ModelConfig {
    transducer: Unused<3>,
    paraformer: Text,
    nemo_ctc: Text,
    whisper: Whisper,
    tdnn: Text,
    tokens: Text,
    num_threads: i32,
    debug: i32,
    provider: Text,
    model_type: Text,
    modeling_unit: Text,
    bpe_vocab: Text,
    telespeech_ctc: Text,
    sense_voice: SenseVoice,
    moonshine: Unused<5>,
    fire_red_asr: Unused<2>,
    dolphin: Text,
    zipformer_ctc: Text,
    canary: Canary,
    wenet_ctc: Text,
    omnilingual: Text,
    medasr: Text,
    funasr_nano: FunAsr,
    fire_red_asr_ctc: Text,
    qwen3_asr: Qwen3,
    cohere_transcribe: Cohere,
    w2v_bert_ctc: Text,
    kaldi: Text,
}

#[repr(C)]
struct Scaled {
    text: Text,
    scale: f32,
}

#[repr(C)]
struct RecognizerConfig {
    sample_rate: i32,
    feature_dim: i32,
    model: ModelConfig,
    lm: Scaled,
    decoding_method: Text,
    max_active_paths: i32,
    hotwords: Scaled,
    rule_fsts: Text,
    rule_fars: Text,
    blank_penalty: f32,
    homophones: Unused<3>,
    ctc_graph: Text,
    ctc_max_active: i32,
}

#[repr(C)]
struct FinderModel {
    model: Text,
    threshold: f32,
    min_silence: f32,
    min_speech: f32,
    window: i32,
    max_speech: f32,
}

#[repr(C)]
struct FinderConfig {
    silero: FinderModel,
    sample_rate: i32,
    num_threads: i32,
    provider: Text,
    debug: i32,
    ten: FinderModel,
}

#[repr(C)]
struct Segment {
    start: i64,
    samples: *const f32,
    count: i32,
}

#[repr(C)]
struct Resampled {
    samples: *const f32,
    count: i32,
}

#[repr(C)]
struct Vits {
    texts: Unused<4>,
    scales: [f32; 3],
    dict_dir: Text,
}

#[repr(C)]
struct Matcha {
    texts: Unused<5>,
    scales: [f32; 2],
    dict_dir: Text,
}

#[repr(C)]
struct Kokoro {
    model: Text,
    voices: Text,
    tokens: Text,
    data_dir: Text,
    length_scale: f32,
    dict_dir: Text,
    lexicon: Text,
    lang: Text,
}

#[repr(C)]
struct Kitten {
    texts: Unused<4>,
    length_scale: f32,
    lexicon: Text,
}

#[repr(C)]
struct Zipvoice {
    texts: Unused<6>,
    numbers: [f32; 4],
}

#[repr(C)]
struct Pocket {
    texts: Unused<7>,
    capacity: i32,
}

#[repr(C)]
struct VoiceModel {
    vits: Vits,
    num_threads: i32,
    debug: i32,
    provider: Text,
    matcha: Matcha,
    kokoro: Kokoro,
    kitten: Kitten,
    zipvoice: Zipvoice,
    pocket: Pocket,
    /// Duration, text, vector and vocoder models, settings, letters and voices.
    supertonic: Unused<7>,
}

#[repr(C)]
struct VoiceConfig {
    model: VoiceModel,
    rule_fsts: Text,
    max_sentences: i32,
    rule_fars: Text,
    silence_scale: f32,
}

#[repr(C)]
struct SpeakConfig {
    silence_scale: f32,
    speed: f32,
    speaker: i32,
    reference: *const f32,
    reference_numbers: [i32; 2],
    reference_text: Text,
    steps: i32,
    extra: Text,
    sounds: *const i32,
    sounds_lengths: *const i32,
    sounds_count: i32,
    tokens: *const Text,
    tokens_lengths: *const i32,
    tokens_count: i32,
}

#[repr(C)]
struct Spoken {
    samples: *const f32,
    count: i32,
    rate: i32,
}

// As a C compiler says of the header, on 64-bit Windows and Linux.
const _: () = assert!(size_of::<RecognizerConfig>() == 640);
const _: () = assert!(size_of::<ModelConfig>() == 520);
const _: () = assert!(size_of::<FinderConfig>() == 88);
const _: () = assert!(size_of::<VoiceModel>() == 424);
const _: () = assert!(std::mem::offset_of!(VoiceModel, kokoro) == 128);
const _: () = assert!(std::mem::offset_of!(VoiceModel, supertonic) == 368);
const _: () = assert!(size_of::<VoiceConfig>() == 456);
const _: () = assert!(size_of::<SpeakConfig>() == 104);

/// Declares the functions and finds all of them when the library is opened.
macro_rules! functions {
    ($($name:ident = $symbol:literal: fn($($argument:ty),*) $(-> $result:ty)?;)*) => {
        struct Functions {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl Functions {
            /// # Safety
            /// The library must be sherpa-onnx of the version that the types here are for.
            unsafe fn find(library: &libloading::Library) -> Result<Self, libloading::Error> {
                // SAFETY: promised by the caller. The pointers are used only while the library is open.
                unsafe { Ok(Self { $($name: *library.get($symbol)?,)* }) }
            }
        }
    };
}

functions! {
    new_recognizer = b"SherpaOnnxCreateOfflineRecognizer": fn(*const RecognizerConfig) -> Handle;
    end_recognizer = b"SherpaOnnxDestroyOfflineRecognizer": fn(Handle);
    new_stream = b"SherpaOnnxCreateOfflineStream": fn(Handle) -> Handle;
    end_stream = b"SherpaOnnxDestroyOfflineStream": fn(Handle);
    accept = b"SherpaOnnxAcceptWaveformOffline": fn(Handle, i32, *const f32, i32);
    decode = b"SherpaOnnxDecodeOfflineStream": fn(Handle, Handle);
    result = b"SherpaOnnxGetOfflineStreamResultAsJson": fn(Handle) -> Text;
    end_result = b"SherpaOnnxDestroyOfflineStreamResultJson": fn(Text);
    new_finder = b"SherpaOnnxCreateVoiceActivityDetector": fn(*const FinderConfig, f32) -> Handle;
    end_finder = b"SherpaOnnxDestroyVoiceActivityDetector": fn(Handle);
    listen = b"SherpaOnnxVoiceActivityDetectorAcceptWaveform": fn(Handle, *const f32, i32);
    is_empty = b"SherpaOnnxVoiceActivityDetectorEmpty": fn(Handle) -> i32;
    front = b"SherpaOnnxVoiceActivityDetectorFront": fn(Handle) -> *const Segment;
    end_segment = b"SherpaOnnxDestroySpeechSegment": fn(*const Segment);
    pop = b"SherpaOnnxVoiceActivityDetectorPop": fn(Handle);
    flush = b"SherpaOnnxVoiceActivityDetectorFlush": fn(Handle);
    reset = b"SherpaOnnxVoiceActivityDetectorReset": fn(Handle);
    new_resampler = b"SherpaOnnxCreateLinearResampler": fn(i32, i32, f32, i32) -> Handle;
    end_resampler = b"SherpaOnnxDestroyLinearResampler": fn(Handle);
    resample = b"SherpaOnnxLinearResamplerResample": fn(Handle, *const f32, i32, i32) -> *const Resampled;
    end_resampled = b"SherpaOnnxLinearResamplerResampleFree": fn(*const Resampled);
    new_voice = b"SherpaOnnxCreateOfflineTts": fn(*const VoiceConfig) -> Handle;
    end_voice = b"SherpaOnnxDestroyOfflineTts": fn(Handle);
    speak = b"SherpaOnnxOfflineTtsGenerateWithConfig": fn(Handle, Text, *const SpeakConfig, Handle, Handle) -> *const Spoken;
    end_spoken = b"SherpaOnnxDestroyOfflineTtsGeneratedAudio": fn(*const Spoken);
}

/// sherpa-onnx, open.
pub struct Library {
    functions: Functions,
    // Closed last.
    _library: libloading::Library,
    _runtime: libloading::Library,
}

impl Library {
    /// Only from this folder. ONNX Runtime goes first, because Windows has an old one of its own that would be
    /// taken otherwise.
    pub fn open(folder: &Path) -> Result<Arc<Self>, Failure> {
        let names = if cfg!(windows) {
            ["onnxruntime.dll", "sherpa-onnx-c-api.dll"]
        } else {
            ["libonnxruntime.so", "libsherpa-onnx-c-api.so"]
        };
        let [runtime, library] = names.map(|name| {
            // SAFETY: both are the libraries that this version was built with, checked by the script that puts
            // them there. What they do when they are loaded happens in a process that is locked down.
            unsafe { load(&folder.join(name)) }.map_err(|_| Failure::NotAvailable)
        });
        let (runtime, library) = (runtime?, library?);
        // SAFETY: this function takes nothing and returns a text that is never freed, in every version. The
        // others are used only after the version was compared.
        unsafe {
            let version = library
                .get::<unsafe extern "C" fn() -> Text>(b"SherpaOnnxGetVersionStr")
                .map_err(|_| Failure::NotAvailable)?();
            if version.is_null() || CStr::from_ptr(version).to_bytes() != VERSION.as_bytes() {
                return Err(Failure::ProgramTooOld);
            }
            Ok(Arc::new(Self {
                functions: Functions::find(&library).map_err(|_| Failure::NotAvailable)?,
                _library: library,
                _runtime: runtime,
            }))
        }
    }

    /// Empty if it cannot be done.
    pub fn resample(&self, samples: &[f32], from: u32, to: u32) -> Vec<f32> {
        let call = &self.functions;
        let (Ok(count), Ok(rate), Ok(goal)) = (
            i32::try_from(samples.len()),
            i32::try_from(from),
            i32::try_from(to),
        ) else {
            return Vec::new();
        };
        // The filter lets through what the lower of the two rates can hold.
        let cutoff = 0.99 * 0.5 * from.min(to) as f32;
        // SAFETY: the pointer and the count belong together, results are checked, copied and freed once.
        unsafe {
            let resampler = (call.new_resampler)(rate, goal, cutoff, 6);
            if resampler.is_null() {
                return Vec::new();
            }
            let result = (call.resample)(resampler, samples.as_ptr(), count, 1);
            let mut done = Vec::new();
            if !result.is_null() {
                done = copied((*result).samples, (*result).count);
                (call.end_resampled)(result);
            }
            (call.end_resampler)(resampler);
            done
        }
    }
}

/// # Safety
/// What the library does when it is loaded must be sound.
unsafe fn load(path: &Path) -> Result<libloading::Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
        // SAFETY: promised by the caller. What it needs itself is looked for in its own folder first.
        unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map(Into::into)
    }
    #[cfg(not(windows))]
    // SAFETY: promised by the caller.
    unsafe {
        libloading::Library::new(path)
    }
}

/// # Safety
/// If the pointer is not null, there must be this many samples.
unsafe fn copied(samples: *const f32, count: i32) -> Vec<f32> {
    match usize::try_from(count) {
        // SAFETY: promised by the caller.
        Ok(count) if !samples.is_null() => unsafe {
            std::slice::from_raw_parts(samples, count).to_vec()
        },
        _ => Vec::new(),
    }
}

/// A model that is open.
pub struct Recognizer {
    library: Arc<Library>,
    handle: Handle,
}

impl Recognizer {
    /// `files` are names in the current folder: encoder and decoder, or one model, and then the tokens.
    pub fn new(library: &Arc<Library>, kind: Kind, files: &[&str], threads: i32) -> Option<Self> {
        let files: Vec<CString> = files
            .iter()
            .map(|name| CString::new(*name).ok())
            .collect::<Option<_>>()?;
        // SAFETY: numbers and pointers, for which zero means unset.
        let mut config: RecognizerConfig = unsafe { zeroed() };
        config.sample_rate = 16_000;
        config.feature_dim = 80;
        config.decoding_method = c"greedy_search".as_ptr();
        config.model.num_threads = threads;
        config.model.provider = c"cpu".as_ptr();
        match (kind, files.as_slice()) {
            (Kind::Whisper, [encoder, decoder, tokens]) => {
                config.model.whisper.encoder = encoder.as_ptr();
                config.model.whisper.decoder = decoder.as_ptr();
                config.model.whisper.task = c"transcribe".as_ptr();
                config.model.whisper.tail_paddings = -1;
                config.model.tokens = tokens.as_ptr();
            }
            (Kind::Conformer, [model, tokens]) => {
                config.model.nemo_ctc = model.as_ptr();
                config.model.tokens = tokens.as_ptr();
            }
            _ => return None,
        }
        // SAFETY: the texts outlive the call, and the library copies them.
        let handle = unsafe { (library.functions.new_recognizer)(&raw const config) };
        (!handle.is_null()).then(|| Self {
            library: Arc::clone(library),
            handle,
        })
    }

    /// What is said in up to half a minute. Empty if nothing was understood.
    pub fn text(&self, rate: u32, samples: &[f32]) -> String {
        let call = &self.library.functions;
        let (Ok(count), Ok(rate)) = (i32::try_from(samples.len()), i32::try_from(rate)) else {
            return String::new();
        };
        // SAFETY: the pointer and the count belong together, results are checked, copied and freed once.
        let json = unsafe {
            let stream = (call.new_stream)(self.handle);
            if stream.is_null() {
                return String::new();
            }
            (call.accept)(stream, rate, samples.as_ptr(), count);
            (call.decode)(self.handle, stream);
            let result = (call.result)(stream);
            let mut json = Vec::new();
            if !result.is_null() {
                json = CStr::from_ptr(result).to_bytes().to_vec();
                (call.end_result)(result);
            }
            (call.end_stream)(stream);
            json
        };
        #[derive(serde::Deserialize)]
        struct Result {
            text: String,
        }
        serde_json::from_slice(&json).map_or_else(
            |_| String::new(),
            |result: Result| result.text.trim().to_owned(),
        )
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // SAFETY: made by the matching call and not used after this.
        unsafe { (self.library.functions.end_recognizer)(self.handle) }
    }
}

/// A voice that is open.
pub struct Voice {
    library: Arc<Library>,
    handle: Handle,
}

/// What a voice is given to say.
pub enum Line<'a> {
    /// Signs for sounds, for Kokoro.
    Sounds(&'a str),
    /// Letters, for Supertonic. `hindi` is how it reads Latin letters and the melody.
    Letters { text: &'a str, hindi: bool },
}

impl Voice {
    /// `files` are names in the current folder, in the order of the list of voices.
    pub fn new(library: &Arc<Library>, kind: Kind, files: &[&str], threads: i32) -> Option<Self> {
        let files: Vec<CString> = files
            .iter()
            .map(|name| CString::new(*name).ok())
            .collect::<Option<_>>()?;
        // SAFETY: numbers and pointers, for which zero means unset.
        let mut config: VoiceConfig = unsafe { zeroed() };
        config.model.num_threads = threads;
        config.model.provider = c"cpu".as_ptr();
        config.max_sentences = 1;
        match (kind, files.as_slice()) {
            // The list of words is ours to read: the library would leave out words that it does not have.
            (Kind::Kokoro, [model, voice, _words, tokens]) => {
                config.model.kokoro.model = model.as_ptr();
                config.model.kokoro.voices = voice.as_ptr();
                config.model.kokoro.tokens = tokens.as_ptr();
                config.model.kokoro.length_scale = 1.0;
            }
            (Kind::Supertonic, files) if files.len() == 7 => {
                for (to, file) in config.model.supertonic.iter_mut().zip(files) {
                    *to = file.as_ptr();
                }
            }
            _ => return None,
        }
        // SAFETY: the texts outlive the call, and the library copies them.
        let handle = unsafe { (library.functions.new_voice)(&raw const config) };
        (!handle.is_null()).then(|| Self {
            library: Arc::clone(library),
            handle,
        })
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// The sound of one sentence and its samples a second. Empty if it cannot be said.
    pub fn say(&self, line: &Line<'_>) -> (u32, Vec<f32>) {
        let call = &self.library.functions;
        // SAFETY: numbers and pointers, for which zero means unset.
        let mut config: SpeakConfig = unsafe { zeroed() };
        config.speed = 1.0;
        config.silence_scale = 0.2;
        let mut sounds: Vec<i32> = Vec::new();
        let mut text = CString::default();
        match line {
            Line::Sounds(signs) => {
                sounds.extend(signs.chars().map(|sign| sign as i32));
                // "Heart", the best of its voices according to its makers.
                config.speaker = 3;
            }
            Line::Letters {
                text: letters,
                hindi,
            } => {
                let Ok(letters) = CString::new(*letters) else {
                    return (0, Vec::new());
                };
                text = letters;
                // The first voice, a woman's. Five steps are what its makers use.
                config.steps = 5;
                config.extra = if *hindi {
                    c"{\"lang\":\"hi\"}"
                } else {
                    c"{\"lang\":\"en\"}"
                }
                .as_ptr();
            }
        }
        let Ok(length) = i32::try_from(sounds.len()) else {
            return (0, Vec::new());
        };
        if length > 0 {
            config.sounds = sounds.as_ptr();
            config.sounds_lengths = &raw const length;
            config.sounds_count = 1;
        } else if text.is_empty() {
            return (0, Vec::new());
        }
        // SAFETY: everything that is pointed to outlives the call. No function is given to call back. The
        // result is checked, copied and freed once.
        unsafe {
            let spoken = (call.speak)(
                self.handle,
                text.as_ptr(),
                &raw const config,
                std::ptr::null(),
                std::ptr::null(),
            );
            if spoken.is_null() {
                return (0, Vec::new());
            }
            let samples = copied((*spoken).samples, (*spoken).count);
            let rate = u32::try_from((*spoken).rate).unwrap_or(0);
            (call.end_spoken)(spoken);
            (rate, samples)
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: made by the matching call and not used after this.
        unsafe { (self.library.functions.end_voice)(self.handle) }
    }
}

/// Finds the parts of a recording in which somebody speaks (Silero VAD). It also cuts long speech, because
/// Whisper hears no more than 30 seconds at once.
pub struct SpeechFinder {
    library: Arc<Library>,
    handle: Handle,
}

impl SpeechFinder {
    /// `file` is a name in the current folder.
    pub fn new(library: &Arc<Library>, file: &str) -> Option<Self> {
        let file = CString::new(file).ok()?;
        // SAFETY: numbers and pointers, for which zero means unset.
        let mut config: FinderConfig = unsafe { zeroed() };
        config.silero = FinderModel {
            model: file.as_ptr(),
            threshold: 0.5,
            min_silence: 0.5,
            min_speech: 0.1,
            window: 512,
            max_speech: 20.0,
        };
        config.sample_rate = 16_000;
        config.num_threads = 1;
        config.provider = c"cpu".as_ptr();
        // SAFETY: the text outlives the call, and the library copies it.
        let handle = unsafe { (library.functions.new_finder)(&raw const config, 60.0) };
        (!handle.is_null()).then(|| Self {
            library: Arc::clone(library),
            handle,
        })
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Sound with 16,000 samples a second.
    pub fn listen(&self, samples: &[f32]) {
        if let Ok(count) = i32::try_from(samples.len()) {
            // SAFETY: the pointer and the count belong together.
            unsafe { (self.library.functions.listen)(self.handle, samples.as_ptr(), count) }
        }
    }

    /// Ends speech that still goes on when the recording ends.
    pub fn finish(&self) {
        // SAFETY: the handle is open.
        unsafe { (self.library.functions.flush)(self.handle) }
    }

    /// Starts anew at zero.
    pub fn reset(&self) {
        // SAFETY: the handle is open.
        unsafe { (self.library.functions.reset)(self.handle) }
    }

    /// The next part with speech that has ended: at which sample it starts, and the sound.
    pub fn next(&self) -> Option<(usize, Vec<f32>)> {
        let call = &self.library.functions;
        // SAFETY: the handle is open. The result is checked, copied and freed once.
        unsafe {
            if (call.is_empty)(self.handle) != 0 {
                return None;
            }
            let segment = (call.front)(self.handle);
            let found = (!segment.is_null()).then(|| {
                let start = usize::try_from((*segment).start).unwrap_or(0);
                let samples = copied((*segment).samples, (*segment).count);
                (call.end_segment)(segment);
                (start, samples)
            });
            (call.pop)(self.handle);
            found
        }
    }
}

impl Drop for SpeechFinder {
    fn drop(&mut self) {
        // SAFETY: made by the matching call and not used after this.
        unsafe { (self.library.functions.end_finder)(self.handle) }
    }
}
