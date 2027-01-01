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

// As a C compiler says of the header, on 64-bit Windows and Linux.
const _: () = assert!(size_of::<RecognizerConfig>() == 640);
const _: () = assert!(size_of::<ModelConfig>() == 520);
const _: () = assert!(size_of::<FinderConfig>() == 88);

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
