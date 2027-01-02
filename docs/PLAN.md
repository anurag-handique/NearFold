# Neofile: technical plan

Status, 1 January 2027:

- **Stages 0, 1a, 1b and 1c** are built and tested on Windows. Open: the present
  installers on a real PC, each screen's states with real conditions, and a rule on GitHub that stops a merge when a check
  fails.
- **Stage 2** is built. Text inside documents is read, searched and shown, and what is inside a ZIP file can be
  listed. Scanned pages in PDFs can be read too, when the person switches it on, and so can JPG and PNG pictures
  (DOC-05). Documents inside ZIP files are read, PDFs too. RAR files are
  listed only.
- **Stage 3** has started. This PC's memory, processor, graphics and disk are shown (RES-02). Models can be
  added, search by meaning works, and questions about documents are answered with checked sources. All of it is off
  until the person switches it on and adds a model file. It was tried with the real models on Linux, not on Windows yet.
  Names, dates and amounts are found in documents with fixed rules, without a model. Summaries, suggestions
  and requests in own words are in the app, but no real model has been tried with them.
- **Stage 4** is partly built: saved searches, tags, collections, notes, bookmarks, own shortcuts, similar
  documents, empty folders and old files, and the details of music and videos (DOC-10). The organiser is switched
  on: it moves the files of one folder after approval, on one drive, and can undo it. Tables, reading
  and extracting ZIP files, versions of a document, the space map, cleanup suggestions, export, reports and recent files are in
  the app, but nobody has tried them by hand on Windows.
- **Stages 5 to 7** are a proposal. The limits on background work (RES-03), from stage 6, work.
  Scheduled scans, storage history, names and links, a timeline, reminders and checks are in the app, but nobody has tried them
  by hand on Windows. Rules, watched folders, the graph, code search, the encrypted vault with a lock
  screen, voice, transcripts, licences and an update check are in the app too, and wait for the same. The vault has had no
  outside review, and a release does not wait for one (D-17). Builds stay unsigned for now (D-28).

[FEATURES.md](FEATURES.md) shows what has been proven, and [untested/](untested/README.md) what nobody has tried by hand yet.
Source: *Product Vision, Initial Plan & Claude Code Handover*. Priority order when goals conflict:
reliability, privacy, safety, performance, useful intelligence, advanced features, visual polish.

Start at [README.md](README.md) for the full set of documents. Companion files: [schema.sql](schema.sql), [DEPENDENCIES.md](DEPENDENCIES.md), [THREAT-MODEL.md](THREAT-MODEL.md).

## 1. The product

A desktop app that indexes folders you approve, finds files by name, metadata and content, and later
answers questions about them with citations. Everything runs on your machine. It works without any AI
model, without an account and without a network connection. It never changes your files without a
preview and your approval.

## 2. Feasibility and risks

Feasible with the recommended stack. The MVP is ordinary engineering; the hard parts are reliability
on real disks and, later, AI quality on modest hardware.

This development machine: i7-9850H, 16 GB RAM, Quadro P620, Windows 11, 242 GB free. It is a sound
baseline. The P620 is an entry-level GPU, so plan for CPU inference in Phase 3.

| Risk | Effect | Response |
|---|---|---|
| Cloud-only files (OneDrive and similar) | Reading them downloads them: network use and disk growth | Check the recall-on-access attributes; index metadata only, never open |
| Junctions and symlinks | Loops, double counting, leaving the approved folder | Do not follow links; record them as skipped |
| Removed or sleeping drive | A rescan could "delete" the whole index for it | Mark the root unavailable; reconcile only after a completed walk |
| Folder that cannot be read | Its files look deleted | Keep its old entries, report the error |
| Antivirus and locked files | Slow or failing reads | Record and continue; never fail the scan |
| Hashing everything | Hours of disk I/O on first run | Hash only files whose size matches another file |
| Opening a found `.exe` or script | The app would execute indexed content | Offer "Show in folder" only for executable types |
| WebView2 and Linux WebKitGTK differences | Layout and behaviour drift | Test both; no engine-specific features |
| PDF, OCR and office parsing (Phase 2) | Crashes or memory blow-ups on bad input | Separate worker process with memory and time limits (built) |
| Linux is tested only in a cloud container | A real desktop can behave differently | Try a virtual machine or PC before calling it supported |
| Name "Neofile" | The owner has neofile.online. Other apps with the name and trademark registers not checked | Check both before publishing |

"99.9% accuracy" applies where it can be measured: index completeness against the disk, duplicate
detection (exact by full hash) and search recall on a test corpus. OCR and AI answers cannot promise
it; they show confidence and sources instead.

## 3. Smallest useful MVP

**Milestone 1 (the proof of concept):** choose a folder, scan it, store metadata in SQLite, search
names and metadata, open or reveal a result. Pause, cancel, incremental rescan, visible errors.
Fully offline.

The full MVP then adds exact duplicates, a storage and large-file view, and text extraction with
full-text search. OCR follows as an optional worker.

## 4. Components and data flow

```
React UI (WebView)          no filesystem, shell or network permission
   |  typed commands                        ^ progress, asked for twice a second
   v                                        |
Tauri layer                 validates every argument; speaks in IDs, not paths
   v
Core library (no Tauri dependency, fully testable)
   policy ── roots, exclusions, link and cloud-file rules
   scanner ── own parallel walk ──bounded channel──> single writer ──> SQLite (WAL)
   search ── read-only connections <── SQLite + FTS5
   platform ── windows.rs / linux.rs
   (Phase 2+) extraction and AI in separate worker processes

Your files ──read only──> scanner          Nothing crosses the machine boundary.
```

Speed decisions:
- One writer thread committing in batches; searches use their own read connections, so typing stays
  responsive during a scan.
- A rescan compares size and modified time and does not open unchanged files.
- Duplicates in three stages: same size, then first and last 64 KiB, then full BLAKE3.
- The UI receives pages of results and renders only visible rows.

## 5. Repository structure

```
filepilot/
  Cargo.toml                  workspace
  crates/
    core/                     policy, scanner, db, search, organise, platform/  (no UI dependency)
      migrations/             0001_init.sql to 0016_pieces.sql
      tests/                  scan, rescan, search, copies, texts, recovery, privacy, organise and more
    protocol/                 messages between the app and the reading process
    extract-worker/           the separate process that reads documents
    extract-office/ extract-pdf/ media-info/   its readers
    hardware/                 what this PC has
    model-store/ model-runner/ vector-search/ answer-check/ assistant/     models, search by meaning, answers
    storage-insights/ export/ reports/         space map, storage history, suggestions, saved copies
    schedule/ recent/          when a scan is due, and what is recent
    tables/ zip-read/ versions/ fields/ knowledge/   tables, ZIP files, versions, names and dates
    suggest/                                         names, tags and folders that a model suggests
    code-map/                                        projects, definitions and comments of code files
    pieces/                                          cleaned text, cut into pieces for answers
    vault/                                           encrypted copies of files, and their format
    speech/                                          speech to text, in a process of its own
    rules/ watch/                                    file rules, and folders that are watched
    corpus/ hostile-corpus/ answer-eval/       test data; never shipped
  src-tauri/                  thin command layer, capabilities/, tauri.conf.json
  ui/src/                     app shell, features/{overview,files,ask,collections,storage,activity,organise,privacy,settings}
  docs/
```


## 6. Interface direction

Palette, screens and rules are in [DESIGN.md](DESIGN.md); every setting is in [SETTINGS.md](SETTINGS.md).

Compact, quiet, keyboard-first. Narrow left rail, search box always at the top, dense virtualised
table, details pane on the right. System fonts (Segoe UI Variable on Windows), one accent colour,
neutral surfaces, light and dark from shared tokens, no gradients, motion only to show state.
`Ctrl+K` focuses search. Only views that work are shown: no placeholder navigation.

## 7. Stages and acceptance

| Stage | Delivers | Done when |
|---|---|---|
| 0 | Toolchain, empty Tauri shell, licence check in the build | `cargo test` and a release build pass on Windows |
| 1a | Core: schema, scanner, incremental rescan, search | Tests pass for new, changed, moved, removed, denied and linked files |
| 1b | UI for milestone 1 | A real folder is scanned and searched; works with networking off |
| 1c | Duplicates, storage view, benchmarks | Measured on 1k, 10k, 100k files; results recorded |
| 2 | Extraction, FTS over content, OCR worker | A search hit opens the source with page/sheet/slide |
| 3 | Local models, grounded answers | Every answer cites passages or says it cannot tell |
| 4 | Organiser with preview, log, undo | No write happens without approval |
| 5-7 | Voice, advanced features, installers | As in the handover |

Initial targets, to be confirmed by measurement (not claims): search under 50 ms at 100k files,
window usable within 1 s, idle memory under 200 MB including the WebView.

Measured in stage 1c on the machine in section 2, 31 December 2026: release build of the core without a
window, at low priority, two runs, generated files of about 1 KB on the internal drive. Searches are the
median of 30, with the slowest in brackets. A first scan right after a restart has not been measured.

| | 1,000 files | 10,000 files | 100,000 files |
|---|---|---|---|
| First scan | 0.07 s | 0.5 to 0.6 s | 5.8 to 6.2 s |
| Rescan with nothing changed | 20 ms | 30 to 37 ms | 0.19 to 0.20 s |
| Search for a word | 0.8 ms (1.2) | 1.8 ms (3.5) | 11 ms (18) |
| Search for one letter | 0.3 ms (0.7) | 0.4 ms (1.6) | 2.4 ms (15) |
| Search for two letters | 0.3 ms (0.5) | 0.5 ms (1.1) | 4.5 ms (9.5) |
| Newest first, no text | 0.2 ms | 0.2 ms | 0.3 ms |
| Storage totals | 0.9 ms | 7 ms | 87 ms (113) |
| Finding copies, files not read recently | 0.9 s | 19 s | 88 s |
| Finding copies, files read shortly before | 0.1 s | 1.0 s | 15 s |
| Finding copies again, nothing changed | 0.03 to 0.05 s | 0.4 s | 4.4 s |
| Index size | 0.7 MB | 4 MB | 38 MB |

The first check for copies depends mostly on how quickly Windows opens files. The virus scanner is a likely
cause of the difference, but that was not tested. These files are small and nearly all have a file of the
same size, so this is a hard case for the number of files and an easy one for the amount of data.

One and two letter searches took 77 ms at 100,000 files in stage 1a. They now stop at the first full page
of matches. Repeat with
`cargo run --release -p neofile-core --example measure -- <folder made by neofile-corpus>`.

Measured again on 1 January 2027, on Linux in a cloud container with 30,000 generated files, two runs each: the app before
and after the parts of that night (watching, rules, code, vault, voice, transcripts, PDF tables). First scan 1.0 to
1.1 s with both, a word 3.7 ms with both, finding copies 0.7 s with both. A rescan with nothing changed took 64 to 84 ms
before and 70 to 108 ms after, close to the spread between runs. Reading text was not part of this.

Measured in stage 2 on the same machine: 30,000 generated files, read shortly before, two runs of each mode.
A search ran twenty times a second meanwhile. "Another busy program" keeps all twelve threads of the
processor working, and the share is how much of its speed it keeps while copies are being found.

| | Eco | Balanced | Performance |
|---|---|---|---|
| Processor use while scanning | 0.5 cores | 1.0 to 1.1 cores | 1.1 cores |
| Processor use while finding copies | 0.5 cores | 2.1 cores | 2.5 cores |
| First scan | 4.2 to 4.3 s | 1.8 s | 1.9 to 2.0 s |
| Finding copies | 18 s | 4.9 to 5.4 s | 4.8 to 5.1 s |
| Search meanwhile, median (slowest) | 2 to 6 ms (25) | 2 to 12 ms (28) | 2 to 11 ms (51) |
| Another busy program keeps | all | 97 to 100% | 66 to 77% |
| First scan next to a busy program, one run | not measured | over 45 s, when that program stopped | 6 s |

On a PC with nothing else to do, Performance was not faster than Balanced here. It helps when other
programs are busy: Balanced then waits for them almost completely. Repeat with
`cargo run --release -p neofile-core --example load -- <folder> <mode>`; processor use was read from outside.
The load on Linux and on battery has not been measured.

## 8. Decisions still open

None of these blocks milestone 1; each has a default. Options and trade-offs are in
[DECISIONS.md](DECISIONS.md).

| Decision | Options | Default for now |
|---|---|---|
| App licence | settled 30 December 2026 | MIT/Apache-2.0 dual (D-02) |
| Product name | settled 2 January 2027 | Neofile (was FilePilot, then Nearfold; both names belong to others) |
| Minimum Windows | settled 30 December 2026 | Windows 11 supported; Windows 10 best effort until tested (D-03) |
| Linux targets and testing | settled 30 December 2026 | CI plus one Ubuntu LTS virtual machine; DEB and AppImage first, RPM later (D-04) |
| Vector search | settled 31 December 2026 | sqlite-vec with exact search, next to FTS5 (D-05). Built and measured on a Windows server; an ordinary PC is still to be measured |
| PDF and OCR | settled 30 December 2026 | pdf_oxide for text, hayro for page images, Tesseract for OCR (D-06, D-07). Speed and memory for scanned pages on Windows are in D-07; PDF text is still to be measured there |
| Database encryption | none, or SQLCipher | None in MVP; see threat model |
| Background monitoring | on or off by default | Off, switched on for each folder (D-13) |
| Model download | in-app, or user-supplied files | Both are built; a download only after consent (D-19) |
| Archives | settled 31 December 2026 | ZIP only for the first release (D-10). RAR files are listed, not unpacked (D-22) |
| Transcription | settled 1 January 2027 | Not part of the first release; built, on request for each file (D-26) |
| macOS | later or never | Later; keep platform code isolated |
| Model runtime | settled 31 December 2026 | llama.cpp with GGUF, as a separate process. First models: Gemma 4 E2B, with Qwen3.5 4B as an option (D-08) |
| Speech output | settled 31 December 2026 | The voices already on the PC (D-15, D-18) |
