# Nearfold: technical plan

Status, 30 December 2026: stages 0, 1a and 1b are built and tested on Windows. Stage 1c is
built except for the network capture and the installers. The rest is a proposal.
[FEATURES.md](FEATURES.md) shows what has been proven.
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
| PDF, OCR and office parsing (Phase 2) | Crashes or memory blow-ups on bad input | Separate worker process with memory and time limits |
| Linux cannot be tested here yet | "Cross-platform" would be unproven | Needs WSL, a VM or CI before any Linux claim |
| Name "Nearfold" | Web addresses and trademark registers not checked | Check both before publishing |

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
    core/                     policy, scanner, db, search, platform/  (no UI dependency)
      migrations/             0001_init.sql, 0002_copies.sql
      tests/                  scan, rescan, search, copies, recovery, permissions, links
  src-tauri/                  thin command layer, capabilities/, tauri.conf.json
  ui/src/                     app shell, features/{overview,files,storage,activity,privacy,settings}
  docs/
```

A second `workers/` crate appears in Phase 2, not before.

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

Measured in stage 1a on the machine in section 2, 30 December 2026: release build of the core without
a window, generated files of about 1 KB on the internal drive, files made shortly before, so Windows
had them in its cache. A first scan after a restart will be slower and has not been measured.

| | 10,000 files | 100,000 files |
|---|---|---|
| First scan | 0.6 to 0.9 s | 6.7 to 6.8 s |
| Rescan with nothing changed | 35 to 64 ms | 0.2 to 0.4 s |
| Search for a word, median (slowest of 30) | 2 ms (3 ms) | 11 ms (17 ms) |
| Search for one or two letters, median (slowest of 30) | 7 ms (8 ms) | 77 ms (113 ms) |
| Newest first, no text, median | 0.3 ms | 0.3 ms |
| Index size | 4 to 7 MB | 38 MB |

One and two letter searches miss the 50 ms target at 100,000 files, because the name index only holds
three-letter pieces. Repeat with
`cargo run --release -p nearfold-core --example measure -- <folder made by nearfold-corpus>`.

## 8. Decisions still open

None of these blocks milestone 1; each has a default. Options and trade-offs are in
[DECISIONS.md](DECISIONS.md).

| Decision | Options | Default for now |
|---|---|---|
| App licence | settled 30 December 2026 | MIT/Apache-2.0 dual (D-02) |
| Product name | settled 30 December 2026 | Nearfold (was FilePilot; that name belongs to another app) |
| Minimum Windows | settled 30 December 2026 | Windows 11 supported; Windows 10 best effort until tested (D-03) |
| Linux targets and testing | settled 30 December 2026 | CI plus one Ubuntu LTS virtual machine; DEB and AppImage first, RPM later (D-04) |
| Vector search | FTS5 only, or an extension | FTS5 only until Phase 3 |
| PDF and OCR | settled 30 December 2026 | pdf_oxide for text, hayro for page images, Tesseract for OCR (D-06, D-07). Windows packaging and speed still to be measured |
| Database encryption | none, or SQLCipher | None in MVP; see threat model |
| Background monitoring | on or off by default | Off |
| Model download | in-app, or user-supplied files | User-supplied first, in-app later |
| Archives, audio/video | scope | ZIP in Phase 2; transcription after v1 |
| macOS | later or never | Later; keep platform code isolated |
| Model runtime | llama.cpp with GGUF, or ONNX Runtime | llama.cpp, decided at stage 3 |
| Speech output | current Piper (GPL-3.0), or a permissive engine | Permissive engine, decided at stage 5 |
