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
| windows-sys (stage 1a, added) | 0.101.0 | MIT OR Apache-2.0 | Lists folders without opening files; opens a file with its usual app and shows it in Explorer (stage 1b); sets the priority of background threads and shows notifications (stage 2); limits on Tesseract, and no crash reports, in the PDF reader (stage 2) | Yes, on Windows |
| webview2-com, windows (stage 1c, already used by Tauri) | 0.39.1, 0.62.2 | MIT; MIT OR Apache-2.0 | Starts WebView2 so that it keeps off the network | Yes, on Windows |
| @tauri-apps/api (stage 1a) | 2.13.0 | Apache-2.0 OR MIT | Calls Rust from the interface | Yes |
| lucide-react (stage 1a) | 1.97.0 | ISC | Icons | Yes |
| @tanstack/react-virtual (stage 1b) | 3.15.6 | MIT | Draws only the visible rows of long lists | Yes |
| pdf_oxide, only `legacy-crypto` (stage 2) | 0.3.82 | MIT OR Apache-2.0 | PDF text (D-06). `ocr`, `ocr-ort`, `gpu` and `tsa-client` stay off: they bring in a network client | Yes |
| hayro (stage 2) | 0.10.0 | Apache-2.0 OR MIT; its fonts are from PDFium, under the `LICENSE_FOXIT` file in `hayro-font` | Pictures of PDF pages for OCR (D-06) | Yes |
| cap (stage 2) | 0.1.2 | MIT OR Apache-2.0 | Memory limit of the PDF worker. Last released in 2023 | Yes |
| serde_json (stage 2) | 1.0.157 | MIT OR Apache-2.0 | Messages to the PDF worker | Yes |
| rustix, `process` (stage 2) | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Limits on Tesseract, and no core dumps | Yes, on Linux |
| sha2 (AI-01) | 0.11.3 | MIT OR Apache-2.0 | SHA-256 checksums of AI model files | Not yet: the app does not use the model store |
| rustix, `fs` (RES-02, AI-01) | 1.1.7 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Free disk space; the model store opens a chosen file without following a link or waiting on a pipe | Not yet, on Linux |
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

`tauri-plugin-dialog` brings in Tauri's file-system plugin for its own types. Nearfold never starts
that plugin and gives the window no permission for either.

"Unmaintained" notices fail the check only for packages we chose ourselves.

## Milestone 1

Packages here that are not in the table above have not been added yet.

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

Planned but not used: `tauri-plugin-opener`, because opening a file needs our own checks right
before the call, and Windows does the rest through `windows-sys`; `ignore`, because the scanner needs each file's ID and cloud state from the
folder listing itself, which `ignore` does not give; `thiserror`, for one small error type; and
`tracing`, because a log that accepts any text cannot promise to leave out paths and contents.

Deliberately left out: Tailwind (plain CSS with tokens is enough), state and component libraries,
an async database layer, and any telemetry, analytics or web font.

## Later, to be re-checked when adopted

| Package | Version | Licence | Stage |
|---|---|---|---|
| calamine | 0.41.0 | MIT | 2 |
| quick-xml, zip | 0.43.0, 9.10.1 | MIT | 2 |
| notify | 9.0.1 | CC0-1.0 (no patent grant) | 6 |
| trash | 5.4.2 | MIT | 4 |

## Read from the projects' own licence files, 30 December 2026

Tesseract is chosen for stage 2 (D-07). None of the others is chosen yet.

| Component | Licence | Note |
|---|---|---|
| llama.cpp, whisper.cpp | MIT | Each model has its own licence |
| Tesseract | Apache-2.0 | 5.3.4 was the version tested, on Linux. Run as a separate program, see below |
| tessdata_fast, English and Hindi | Apache-2.0 | Language data for Tesseract, 5.2 MB |
| Leptonica, needed by Tesseract | BSD-2-Clause | Read from its `master` branch. Its text must ship with it. The picture libraries it uses are not yet reviewed |
| SQLCipher | BSD-style | Only if database encryption is chosen |
| Piper, current repository | GPL-3.0 | The original repository now only points to it. See D-15 in DECISIONS.md |
| openWakeWord code | Apache-2.0 | |
| openWakeWord ready-made models | CC BY-NC-SA 4.0 | Non-commercial only, so not suitable for us as they are |

## Tesseract, a separate program

Decided by Darsana on 30 December 2026: Tesseract is not linked into Nearfold, and the `tesseract`
package is not used. A bad scan can then be stopped without harming the reader. The rules, which
`crates/extract-pdf` enforces:

- It is started by its full path and only from Nearfold's own folder. It is never searched for.
- Its arguments are passed one by one, never through a command shell. It is not given the path of a
  person's file: it receives a picture of the page.
- Its time and memory are limited, and its temporary folder is deleted, also after a crash.
- Windows error reports are off for it and for the PDF worker. Windows keeps that setting for each
  user under the program's file name, so the uninstaller must remove it (REL-01).

Before the first installer with OCR (REL-01, REL-02), record here the exact version and source of the
Tesseract that is shipped, and of every library that comes with it. The installer must include their
licence texts and show the version (REL-04). No installer exists yet, so this is not done.

## Not yet verified

The licences of the libraries that come with Tesseract other than Leptonica, any other text-to-speech engine, and every model and voice
licence. Model weights carry their own terms.
