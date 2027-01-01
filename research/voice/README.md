# Speech engines and models for voice (VOI-01 to VOI-06, DOC-11)

**The part about speaking is out of date:** see "Voices, measured on 1 January 2027" at the end and D-29.

Written 31 December 2026 from public sources, for English and Hindi on an ordinary PC without internet. **Nothing
was downloaded, run or measured here.** Sizes and accuracy are what the sources report. "Not confirmed" means no
reliable source was found or read. Licence notes are not legal advice. The claims were checked again later that day
(see "What was checked again"). The owner's decisions are D-18 in [DECISIONS.md](../../docs/DECISIONS.md).

## Recommendation

| Job | Use | Why |
|---|---|---|
| Engine for listening | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), as a separate process | Apache-2.0, Windows and Linux, a Rust API; also does silence detection and wake words |
| Hindi speech to text | [AI4Bharat IndicConformer](https://github.com/AI4Bharat/IndicConformerASR), Hindi | MIT; far better on Hindi than small Whisper |
| English speech to text | Whisper `small.en` | Open licence, well known, one of the few with a published memory figure |
| Spoken replies | The voices already on the PC (Windows speech; eSpeak NG on Linux) | Nothing to ship, no voice licence to clear |
| Wake word | Leave out of the first version | No Hindi wake word with a usable licence was found |

This is a first choice on other people's numbers. Before deciding, record a short set of made-up commands and
passages in both languages (Indian accents, a noisy room) and measure accuracy, time and memory on a Windows PC.
That needs the owner's yes to download models.

**Why not whisper.cpp for everything?** It is simpler (MIT, the same family as the llama.cpp already chosen) and it
is the fallback. The trouble is Hindi: small Whisper models are weak, and the good one is large and slow on a CPU.
Choosing sherpa-onnx adds a second model runtime (ONNX Runtime, MIT) beside llama.cpp. The person picks the speech
language in settings, as the design shows, so the engine never has to guess it.

## Listening (VOI-02, DOC-11)

| Model | English | Hindi | Size | Memory | Licence |
|---|---|---|---|---|---|
| Whisper tiny, base | yes | unusable: [107 to 109% word error](https://github.com/pulkitsachdeva508-ops/hinglish-asr-bench), wrong script | 75, 142 MiB | about 273, 388 MB | MIT ([whisper.cpp files](https://huggingface.co/ggerganov/whisper.cpp)) |
| Whisper small | yes | weak: 54% ([40 clips](https://github.com/pulkitsachdeva508-ops/hinglish-asr-bench)), 57 to 74% ([another test](https://github.com/LekhNayak/indic-whisper)) | 466 MiB; 181 MiB shrunk | about 852 MB | MIT |
| Whisper large-v3-turbo | yes | fair: 30 to 35% (same two tests); slower than real time on a laptop CPU in the first | 1.5 GiB; 547 MiB shrunk | not confirmed | MIT |
| [Fine-tuned Whisper small](https://huggingface.co/LekhNayak/indic-whisper-small) | unusable: 99% word error, its author | 19 to 20%, [by its own author](https://github.com/LekhNayak/indic-whisper) | 0.2B parameters; file size not confirmed | not confirmed | Apache-2.0 per its page; one person's model |
| [IndicConformer](https://huggingface.co/ai4bharat/indicconformer_stt_hi_hybrid_ctc_rnnt_large) | no | 14.4% for the 600M model in [an independent test](https://sthanika.ai/research/what-it-actually-said) | Hindi model about 120M parameters (523 MB not confirmed); a [third-party ONNX copy](https://huggingface.co/NiranjanYadavIN/indicconformer-sherpa-onnx) about 190 MB | not confirmed | MIT; the maker's page asks for sign-in |
| [Vosk small](https://alphacephei.com/vosk/models) | 9.9% (US), 49% (Indian English) | 21 to 25% | 36 to 42 MB | not confirmed | Apache-2.0 |
| Vosk large | 5.7% (US), 36% (Indian English) | 13 to 15% | 1 to 1.8 GB | not confirmed | Apache-2.0 |
| [Moonshine](https://github.com/moonshine-ai/moonshine) | yes | no Hindi listed | not confirmed | not confirmed | MIT, except older non-streaming models for other languages (non-commercial) |
| [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | yes | no | 714 MB (q8 GGUF) | not confirmed | CC-BY-4.0 |

**The error rates come from different test sets and cannot be compared across rows.** Vosk's figures are its
maker's own. Vosk small is the light choice for a weak PC and is worth including in our own test.

Weak points of the recommendation:

- The 14.4% is for the 600M multilingual model, not the small Hindi-only one. No figure was found for the Hindi
  model or its 190 MB copy, which uses only one of the model's two decoders.
- That copy is one person's conversion. We should convert from the official model ourselves and put its SHA-256 on
  the list of allowed files, as for other models.
- Mixed Hindi and English in one sentence is common and was not assessed.

**Transcription (DOC-11)** can use the same models with [Silero VAD](https://github.com/snakers4/silero-vad) (MIT)
cutting the sound at pauses. Timestamps come from the pieces. It needs the file's sound decoded first, which the app
never does today: that is a new parser for hostile input, in the separate process, and its library is not chosen.

## Speaking (VOI-04)

| Choice | Hindi | Licence | Problem |
|---|---|---|---|
| Windows voices | [Hemant and Kalpana](https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-a-supported-languages-and-voices) | Part of Windows | The person may have to add the voice; offline use not confirmed |
| [eSpeak NG](https://github.com/espeak-ng/espeak-ng) | yes (not listened to) | GPL-3.0 | Only as the system's own program on Linux; sounds robotic |
| [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M/blob/main/VOICES.md) | 4 voices, graded C | Apache-2.0 | Its usual Hindi pronunciation step is eSpeak NG |
| [Moonshine voice](https://github.com/moonshine-ai/moonshine) | yes | Code and most models MIT; the Hindi pronunciation list and word ranking are CC BY-SA | Needs a licence review |
| [Piper](https://github.com/OHF-Voice/piper1-gpl) | 3 voices | Program GPL-3.0 | [pratham](https://huggingface.co/rhasspy/piper-voices/blob/main/hi/hi_IN/pratham/medium/MODEL_CARD) and priyamvada are non-commercial; [rohan](https://huggingface.co/rhasspy/piper-voices/blob/main/hi/hi_IN/rohan/medium/MODEL_CARD) points to the [IIT Madras licence](https://www.iitm.ac.in/donlab/indictts/downloads/license.pdf), which appears to allow commercial use with its notice kept |
| [MMS Hindi](https://huggingface.co/facebook/mms-tts-hin) | yes | CC-BY-NC-4.0 | Non-commercial |
| [Indic Parler-TTS](https://huggingface.co/ai4bharat/indic-parler-tts) | yes | Apache-2.0 | 3.8 GB; too heavy |

sherpa-onnx [removed eSpeak NG in 2.0.0](https://github.com/k2-fsa/sherpa-onnx/blob/master/CHANGELOG.md), which keeps
it clear of GPL. Kokoro in it now needs a pronunciation list supplied to it. No Hindi list was found, so treat Hindi
replies through sherpa-onnx as not available.

## The rest

| Feature | What it needs |
|---|---|
| VOI-01 push-to-talk | [cpal](https://github.com/RustAudio/cpal) (Apache-2.0) for the microphone: WASAPI on Windows, ALSA on Linux. Nothing is recorded unless the key is held; the sound stays in memory and is not saved |
| VOI-03 requests | The text goes through the same fixed list of actions as typed requests (`crates/assistant`). A spoken request is never more trusted than a typed one, and moves still need a click. Sound from a speaker or a video must not be able to approve anything |
| VOI-05 settings | Off by default, a visible listening sign, microphone and speaker choice. No engine needed |
| VOI-06 wake word | [openWakeWord](https://github.com/dscripka/openWakeWord)'s ready models are English and non-commercial (CC BY-NC-SA). sherpa-onnx has keyword spotting; a Hindi model for it was not found |

## Platforms and cost

- Latest sherpa-onnx checked: 2.0.4 (December 2026), Apache-2.0. cpal 0.18.2, Apache-2.0.

- sherpa-onnx, whisper.cpp, Vosk and cpal state Windows and Linux support. None was built here.
- Memory beside the answer model matters: that already takes 2.7 GiB
  ([D-08](../../docs/DECISIONS.md)). Unload speech models when idle and do not keep both loaded on an 8 GB PC.
- The size of the sherpa-onnx and ONNX Runtime programs was not confirmed.
- The Rust binding `whisper-rs` was not checked against `deny.toml`; run whisper.cpp as a separate program, like
  Tesseract, and none is needed.

## What was checked again

31 December 2026, from the linked pages (some through the search tool's stored copies). Confirmed: the Whisper, Vosk,
IndicConformer 600M and fine-tuned error rates; the whisper.cpp unshrunk sizes and memory; the licences of
sherpa-onnx, cpal, IndicConformer (sign-in required), pratham and priyamvada (non-commercial), MMS (non-commercial),
Indic Parler-TTS, Parakeet, Silero, eSpeak NG and openWakeWord's models; Windows' Hindi voices Hemant and Kalpana,
which must be downloaded first. Not confirmed: that those voices speak offline or can be used by another app, the
shrunk Whisper sizes, the Parakeet file size, and the sizes of the sherpa-onnx and ONNX Runtime programs.

## Choices for the owner

1. **Engine:** sherpa-onnx (suggested) or whisper.cpp only.
2. **May models be downloaded for a test?** Needed before anything is decided for good: about 1 GB.
3. **Spoken replies:** the PC's own voices (suggested), or ship a voice after a licence review, or none at first.
4. **Is non-commercial acceptable for any model?** Suggested: no, because the app is MIT/Apache.
5. **Hindi in the first voice version,** or English first and Hindi once measured.
6. **Wake word:** leave out (suggested) or English only.

## Measured on 1 January 2027

Recorded sentences of the FLEURS development sets, two processor threads, sherpa-onnx, on a cloud machine with Linux. WER is the
share of words that are wrong, CER of letters. This is clear reading, so ordinary speech will do worse.

| Model | Recordings | WER | CER | Time for the sound | Memory |
|---|---|---|---|---|---|
| IndicConformer, Hindi | 40 | 11.9 % | 5.0 % | 32 s for 463 s | 562 MB |
| Whisper base.en | 30 | 7.6 % | 3.7 % | 35 s for 271 s | 498 MB |
| Whisper small.en | 30 | 6.1 % | 3.1 % | 91 s for 271 s | 1167 MB |

- In the locked-down program, opening a model takes about 3 seconds with its checksum. Then 9.1 s of English became text in
  1.2 s and 10.6 s of Hindi in 0.7 s.
- A Whisper model for mixed Hindi and English wrote Hindi in Roman letters, so it is not used.
- Not measured: noise, accents, mixed languages, a real microphone, Windows.

## Voices, measured on 1 January 2027

With sherpa-onnx 2.0.4 and two processor threads, on a cloud machine with Linux. To see whether the voices can be understood, our own
speech models listened to them. That says nothing about how pleasant they sound: no person has judged that yet.

| Voice | Download | Time for 1 s of sound | First sound, voice already open | Memory |
|---|---|---|---|---|
| Kokoro v1.0, English, full size | 360 MB | about 0.4 s | 0.7 s | 646 MB |
| Supertonic 3, Hindi, 8 bit, 5 steps | 145 MB | about 0.2 s | 0.4 s | 292 MB |

- Opening a voice, with its checksums, adds 1 to 2 seconds before the first answer.
- Kokoro with 8-bit numbers (114 MB) took about 1.0 s for 1 s of sound. With 16-bit numbers (163 MB) the sound was broken for
  1 of 13 sentences. Neither is used.
- Supertonic's ten voices read four Hindi sentences; between 0 and 6 % of the words were heard wrong. The first voice had none.
- Digits in Hindi text were read in English or garbled, so Nearfold writes them as Hindi words first.
- Kokoro in sherpa-onnx leaves out words that are not in its list, without a sign. Nearfold sounds them out itself.
- Not measured: Windows, a slow PC, a real speaker.
