# Dependency and licence register

Versions and licences were read from crates.io and npm on 30 December 2026. They are the registry
declarations for the package itself. `npm run check` checks the declared licence of every package,
direct or not, against `deny.toml` and `scripts/check-npm-licenses.mjs`. The exact versions in use are
in `Cargo.lock` and `package-lock.json`.

## In use

| Package | Version | Licence | Purpose | Ships |
|---|---|---|---|---|
| tauri | 2.13.1 | Apache-2.0 OR MIT | Desktop shell | Yes |
| react, react-dom | 19.3.1 | MIT | Interface | Yes |
| tauri-plugin-dialog (stage 1a) | 2.9.0 | Apache-2.0 OR MIT | System folder picker, called from Rust only | Yes |
| rusqlite, `bundled` and `functions` (stage 1a) | 0.44.0 | MIT (SQLite: public domain) | Database with FTS5 | Yes |
| crossbeam-channel (stage 1a) | 0.5.17 | MIT OR Apache-2.0 | Bounded scanner queue | Yes |
| serde (stage 1a) | 1.0.230 | MIT OR Apache-2.0 | Command payloads | Yes |
| serde_json (stage 2, in the core) | 1.0.157 | MIT OR Apache-2.0 | Reads and writes the file with exported settings; reads the app config in tests | Yes |
| windows-sys (stage 1a, added) | 0.101.0 | MIT OR Apache-2.0 | Lists folders without opening files; opens a file with its usual app and shows it in Explorer (stage 1b); sets the priority of background threads and shows notifications (stage 2); limits on Tesseract, and no crash reports, in the PDF reader (stage 2); time since the last key press or mouse movement, for scheduled scans (IDX-13); the charge of the battery, whether Windows is locked, and the entry that starts the app with Windows | Yes, on Windows |
| tauri-plugin-single-instance (APP-10) | 2.5.5 | Apache-2.0 OR MIT | A second start shows the window that is open already. Brings `zbus` on Linux | Yes |
| tauri-plugin-global-shortcut (APP-10) | 2.4.1 | Apache-2.0 OR MIT | Keys that open the search from any program, off at first. Brings `global-hotkey` 0.8.0 (Apache-2.0 OR MIT). Used from Rust only | Yes |
| tray-icon, muda (the `tray-icon` part of Tauri) | 0.27.0, 0.22.3 | MIT OR Apache-2.0; Apache-2.0 OR MIT | The icon by the clock and its menu, off at first. On Linux it needs the system's appindicator library | Yes |
| webview2-com, windows (stage 1c, already used by Tauri) | 0.39.1, 0.62.2 | MIT; MIT OR Apache-2.0 | Starts WebView2 so that it keeps off the network; the share panel for a message of the chat; Windows Hello for the lock screen, with windows-future 0.3.2 (MIT OR Apache-2.0), which `windows` uses already | Yes, on Windows |
| @tauri-apps/api (stage 1a) | 2.13.0 | Apache-2.0 OR MIT | Calls Rust from the interface | Yes |
| lucide-react (stage 1a) | 1.97.0 | ISC | Icons | Yes |
| @tanstack/react-virtual (stage 1b) | 3.15.6 | MIT | Draws only the visible rows of long lists | Yes |
| pdf_oxide, only `legacy-crypto` (stage 2) | 0.3.82 | MIT OR Apache-2.0 | PDF text (D-06). `ocr`, `ocr-ort`, `gpu` and `tsa-client` stay off: they bring in a network client | Yes |
| hayro (stage 2) | 0.10.0 | Apache-2.0 OR MIT; its fonts are from PDFium, under the `LICENSE_FOXIT` file in `hayro-font` | Pictures of PDF pages for OCR (D-06) | Yes |
| image, `jpeg` and `png` (stage 2, already used by pdf_oxide) | 0.25.10 | MIT OR Apache-2.0 | Opens photos for OCR, and makes the small pictures of photos and PDF pages, in the same separate process | Yes |
| quick-xml (stage 2) | 0.43.0 | MIT | Reads Word, Excel and PowerPoint files | Yes |
| zip, only `deflate-flate2` (stage 2) | 9.10.1 | MIT | Opens Office files and lists ZIP files. `crates/zip-read` needs exactly this version, because it uses a reader marked unstable | Yes |
| flate2 (stage 2) | 1.2.0 | MIT OR Apache-2.0 | Unpacks them, in safe Rust | Yes |
| encoding_rs, chardetng (stage 2) | 0.8.44, 1.0.0 | (Apache-2.0 OR MIT) AND BSD-3-Clause; Apache-2.0 OR MIT | Recognise and read the encoding of text files | Yes |
| sqlite-vec (SRC-07) | 0.1.9 | MIT OR Apache-2.0 | Stores and searches vectors, linked into the app | Yes |
| getrandom, landlock, enumflags2, libc, seccompiler (AI-02) | 0.4.4, 0.4.8, 0.7.12, 0.2.192, 0.5.0 | MIT OR Apache-2.0; see each package | The access key and, on Linux, the lock-down of the model process | Yes |
| krilla, without its default parts (KNW-08) | 0.8.2 | MIT OR Apache-2.0 | Writes reports as PDF. It brings arrayref, under BSD-2-Clause | Yes |
| harfrust (KNW-08) | 0.16.2 | MIT | Puts the signs of Hindi and other scripts together for a PDF | Yes |
| unicode-linebreak (KNW-08) | 0.1.5 | Apache-2.0 | Finds where a line may end | Yes |
| Noto Sans, Noto Sans Devanagari (KNW-08) | from notofonts.github.io, 31 December 2026 | OFL-1.1 | The letters in a PDF report. Kept in `crates/reports/fonts/` | Yes |
| crc32fast (ARC-04) | 1.5.0 | MIT OR Apache-2.0 | Checksums of the headers in RAR files | Yes |
| base64 (ARC-03) | 0.23.1 | MIT OR Apache-2.0 | Bytes of unpacked files in the worker's JSON messages | Yes |
| cap (stage 2) | 0.1.2 | MIT OR Apache-2.0 | Memory limit of the PDF worker. Last released in 2023 | Yes |
| serde_json (stage 2) | 1.0.157 | MIT OR Apache-2.0 | Messages to the PDF worker | Yes |
| sha2 (AI-01) | 0.11.3 | MIT OR Apache-2.0 | SHA-256 checksums of AI model files | Yes |
| argon2 (ADV-05, D-17) | 0.6.0 | MIT OR Apache-2.0 | Makes a key from the vault's password. Brings `blake2` and `password-hash` | Yes |
| chacha20poly1305, aead-stream (ADV-05, D-17) | 0.11.0, 0.6.0 | Apache-2.0 OR MIT | Encrypt the files of the vault. The first had an audit in 2020, of much older code; none is known for the second | Yes |
| zeroize (ADV-05) | 1.9.2 | Apache-2.0 OR MIT | Wipes keys from memory | Yes |
| ureq, only `native-tls-no-default` (AI-01, D-19) | 3.6.1 | MIT OR Apache-2.0 | Downloads an AI model when the person asks. Brings `ureq-proto`, `utf8-zero`, `der` and `rustls-pki-types` | Yes |
| native-tls (through ureq) | 0.2.18 | MIT OR Apache-2.0 | The system's TLS: `schannel` 0.1.31 (MIT) on Windows, `openssl` 0.10.83 (Apache-2.0) and the system's OpenSSL on Linux | Yes |
| cpal (VOI-01) | 0.18.2 | Apache-2.0 | The microphone: WASAPI on Windows, ALSA on Linux. Brings `dasp_sample`. Building on Linux needs `libasound2-dev` | Yes |
| libloading (VOI-02) | 0.9.1 | ISC | Loads the speech library in its own process | Yes |
| symphonia (DOC-11, D-26) | 0.6.1 | MPL-2.0 | Reads the sound of recordings and videos, in the speech program only. Used unchanged | Yes |
| ropus (DOC-11, D-26) | 0.14.0 | BSD-3-Clause | Opus sound, as in voice messages. Brings `wide` 0.7.33 (Zlib OR Apache-2.0 OR MIT) | Yes |
| rustix, `fs` (RES-02, AI-01) | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Free disk space; the model store opens a chosen file without following a link or waiting on a pipe | Yes, on Linux |
| rustix, `event` and `fs` (ADV-01) | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | `crates/watch` watches folders (inotify) | Watched folders on Linux |
| rustix, `process` (stage 2) | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Limits on Tesseract, and no core dumps | Yes, on Linux |
| tauri-build | 2.8.1 | Apache-2.0 OR MIT | Build | No |
| @tauri-apps/cli | 2.13.1 | Apache-2.0 OR MIT | Build | No |
| vite, @vitejs/plugin-react | 8.4.6, 6.4.0 | MIT | Build | No |
| typescript | 7.1.2 | Apache-2.0 | Type checking | No |
| vitest | 5.1.2 | MIT | Interface tests | No |
| happy-dom (stage 1b) | 21.0.4 | MIT | Page stand-in for interface tests | No |
| @testing-library/react, dom, user-event (stage 1b) | 16.3.3, 10.4.2, 14.6.15 | MIT | Interface tests | No |
| axe-core (stage 1b) | 4.14.1 | MPL-2.0 | Accessibility checks in tests, used unchanged | No |
| oxlint (added) | 1.100.0 | MIT | Interface lint | No |
| @types/react, @types/react-dom (added) | 19.3.4, 19.3.0 | MIT | Types for React | No |
| tempfile (added) | 3.27.0 | MIT OR Apache-2.0 | Temporary folders in tests | No |
| cargo-deny (tool, installed separately) | 0.22.3 | MIT OR Apache-2.0 | Rust licence and advisory check | No |

oxlint was chosen because typescript-eslint 8.79.0 does not accept TypeScript 7.

Indirect packages: most are MIT or Apache-2.0. The Rust ones also include Unicode-3.0, BSD-3-Clause,
Zlib and, for Linux, Apache-2.0 WITH LLVM-exception. Some npm tools use BSD-2-Clause; they are not
shipped. Besides axe-core, two groups use MPL-2.0, which covers those
packages' own files and not the whole app:

- `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` and `selectors`, brought in by Tauri.
  We use them unchanged. The licence list in the installer names them with their source (RELEASE.md).
- `lightningcss`, used by Vite while building. It is not shipped.

`webview2-com-sys` contains the loader from Microsoft's WebView2 SDK, which has its own BSD-3-Clause text.
The installer is made with NSIS 3.13 (zlib licence), which the Tauri command downloads while building.

`tauri-plugin-dialog` brings in Tauri's file-system plugin for its own types. Neofile never starts
that plugin and gives the window no permission for either.

"Unmaintained" notices fail the check only for packages we chose ourselves.

## Milestone 1

All of these are in use, except `tauri-plugin-opener` (see below).

| Package | Version | Licence | Purpose |
|---|---|---|---|
| tauri, tauri-build | 2.13.1, 2.8.1 | Apache-2.0 OR MIT | Desktop shell |
| tauri-plugin-dialog | 2.9.0 | Apache-2.0 OR MIT | Native folder picker (needs Rust 1.94) |
| tauri-plugin-opener | 2.7.3 | Apache-2.0 OR MIT | Open or reveal, called from Rust only |
| rusqlite (`bundled`) | 0.44.0 | MIT (SQLite: public domain) | Database with FTS5 |
| serde | 1.0.230 | MIT OR Apache-2.0 | Command payloads |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | Bounded scanner queue |
| blake3 | 1.8.9 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception; used under Apache-2.0 | Hashes for exact copies. Brings in arrayvec 0.7.9 (MIT OR Apache-2.0) and constant_time_eq 0.6.2 (CC0-1.0 OR MIT-0 OR Apache-2.0) |
| infer | 0.22.0 | MIT | File type from the first bytes. Tauri already used it |
| react, react-dom | 19.3.1 | MIT | UI |
| vite, @vitejs/plugin-react | 8.4.6, 6.4.0 | MIT | Build |
| typescript | 7.1.2 | Apache-2.0 | Type checking |
| @tauri-apps/api, cli | 2.13.0, 2.13.1 | Apache-2.0 OR MIT | UI bridge and tooling |
| @tanstack/react-virtual | 3.15.6 | MIT | Large result lists |
| lucide-react | 1.97.0 | ISC | Icons |
| vitest | 5.1.2 | MIT | UI tests |

Planned but not used: `calamine`, because Excel files are read with `quick-xml` like the other Office files;
`tauri-plugin-opener`, because opening a file needs our own checks right
before the call, and Windows does the rest through `windows-sys`; `ignore`, because the scanner needs each file's ID and cloud state from the
folder listing itself, which `ignore` does not give; `thiserror`, for one small error type; and
`tracing`, because a log that accepts any text cannot promise to leave out paths and contents.

Deliberately left out: Tailwind (plain CSS with tokens is enough), state and component libraries,
an async database layer, and any telemetry, analytics or web font.

## Later, to be re-checked when adopted

| Package | Version | Licence | Stage |
|---|---|---|---|
| notify, not used: `crates/watch` asks the system directly | 9.0.1 | CC0-1.0 (no patent grant) | 6 |
| trash | 5.4.2 | MIT | 4 |

## Read from the projects' own licence files, 30 December 2026

Tesseract is chosen for stage 2 (D-07) and llama.cpp for stage 3 (D-08). None of the others is chosen yet.

| Component | Licence | Note |
|---|---|---|
| llama.cpp, whisper.cpp | MIT | Each model has its own licence |
| Tesseract 5.5.6 | Apache-2.0 | Run as a separate program, see below |
| tessdata_fast, commit 8816944: English, Hindi, and the direction of a page | Apache-2.0 | Data for Tesseract, 16 MB |
| Leptonica 1.87.0, needed by Tesseract | BSD-2-Clause | Built without any picture library, because it is only given plain grey pictures |
| SQLCipher | BSD-style | Only if database encryption is chosen |
| Piper, current repository | GPL-3.0 | The original repository now only points to it. See D-15 in DECISIONS.md |
| openWakeWord code | Apache-2.0 | |
| openWakeWord ready-made models | CC BY-NC-SA 4.0 | Non-commercial only, so not suitable for us as they are |

## Tesseract, a separate program

Decided on 30 December 2026: Tesseract is not linked into Neofile, and the `tesseract`
package is not used. A bad scan can then be stopped without harming the reader. The rules, which
`crates/extract-pdf` enforces:

- It is started by its full path and only from Neofile's own folder. It is never searched for.
- Its arguments are passed one by one, never through a command shell. It is not given the path of a
  person's file: it receives a picture of the page.
- Its time and memory are limited, and its temporary folder is deleted, also after a crash.
- Windows error reports are off for it and for the PDF worker. Windows keeps that setting for each
  user under the program's file name, so the uninstaller must remove it (REL-01).

`scripts/tesseract.mjs` builds it from the public source at the versions above, and refuses a download whose
checksum differs. It leaves out the libraries for pictures, archives and the network that Tesseract can use, so
the program consists of Tesseract, Leptonica and the C++ runtime. Their licence texts are in
`scripts/licences/` and go into the installer.

## llama.cpp, a separate program

The Windows installer holds the official build b13368 of `llama-server` for 64-bit processors, which runs on the
processor only. `scripts/llama.mjs` downloads it from GitHub, refuses a file whose SHA-256 differs, and leaves out the other
tools. Its MIT licence and those of the parts inside it go into the installer. **No model is included.** The Linux
packages come without AI for now.

That build needs Microsoft's C++ runtime and does not bring it. The script copies `msvcp140.dll`, `vcruntime140.dll` and
`vcruntime140_1.dll` from the Visual Studio build tools. They are **not open source**: Microsoft allows passing them on
with a program ("Distributable Code"). The note is in `scripts/licences/msvc-runtime.txt`. The alternative is to build llama.cpp
ourselves with the runtime inside.

Update llama.cpp regularly: nine security holes were published on 10 December 2026.

## sherpa-onnx, for speech

`scripts/speech.mjs` downloads the official build 2.0.4 from GitHub, with ONNX Runtime 1.28.2
inside, and the Silero VAD model v5 from its maker's repository. It refuses a file whose SHA-256 differs. sherpa-onnx is
Apache-2.0; ONNX Runtime and Silero VAD are MIT. Since version 2.0.0 it holds nothing under the GPL: eSpeak NG was taken
out. Only our own program `neofile-speech-host` loads these libraries. The Windows installer includes them; the Linux
packages come without voice for now.

**No speech model is included.** The person can download two: Whisper base.en (MIT, 161 MB) and AI4Bharat IndicConformer
Hindi (MIT, 198 MB), both already converted for sherpa-onnx by others, at one fixed version and checksum.

**No voice is included either.** The person can download two (D-29), at one fixed version and checksum:

| Voice | Size | Licence | Notes |
|---|---|---|---|
| Kokoro 82M v1.0, English | 360 MB | Apache-2.0 | With the word list of Misaki, by the same maker, also Apache-2.0 |
| Supertonic 3, Hindi | 145 MB | OpenRAIL-M | Commercial use is allowed. Its rules for use must be passed on: the download dialog sums them up, and the full text is in the licence file of the app |

## Not yet verified

Any other text-to-speech engine, and every model and voice
licence. Model weights carry their own terms.
