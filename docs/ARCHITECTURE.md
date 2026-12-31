# Architecture

How Nearfold fits together. Reasons for the main choices are in [PLAN.md](PLAN.md); threats are in
[THREAT-MODEL.md](THREAT-MODEL.md). Each picture has an editable Mermaid source of the same name in
`diagrams/`. Change the source and export the picture again; do not edit the picture.

## 1. What is inside the computer, and what is not

Everything needed for the core product stays on the machine. Dashed lines are later and optional.

![System context](diagrams/01-system-context.png)

## 2. Components and who owns them

Every request from the interface, and every action a model proposes, passes through the policy layer.
Extraction and AI run as separate processes, so a crash there does not take the app down.

![Components](diagrams/02-components.png)

Rules that keep teams independent:

- The core library does not depend on Tauri or on the interface, so it can be tested alone.
- Only the writer changes the index. Searches use read-only connections.
- Code specific to Windows or Linux lives in the platform adapters and nowhere else.
- The interface receives IDs and display text. It never sends a path for the core to act on.

## 3. First scan

`start_scan` returns at once. Files are marked missing only after a complete walk.

![First scan](diagrams/03-scan-sequence.png)

## 4. Rescan

This is the logic that stops an unplugged drive from looking like thousands of deleted files.

![Rescan decisions](diagrams/04-rescan-decisions.png)

A file ID can be reused by the operating system, so a move is accepted only when size and modified
time also match. Otherwise the file is treated as new.

## 5. Database, version 1

Drawn from [schema.sql](schema.sql), showing the main columns. The schema was loaded into SQLite 3.55
and a name search returned the expected row.

![Database](diagrams/05-database.png)

The index is now at version 15. Versions 2 to 15 added copies, the job queue, document text, saved searches, tags and
collections, prints for similar documents, notes, vectors for search by meaning, opened files and private folders, tables, documents in ZIP files, names and dates, former places, file rules, definitions and comments in code; the picture still shows version 1. Moved files are recorded in
a database of their own, `changes.db`. Model files are not in the index: the folder `ai-models` holds them. Two tables named in the
handover have no direct match yet: `drives` is covered by `scan_roots.volume_id`, and `file_versions`
needs a design before feature DUP-04.

## 6. Reading documents (stage 2, built)

![Extraction](diagrams/06-extraction.png)

## 7. Ask My Files (stage 3, built)

The last question is kept in memory only. The parts are `src-tauri/src/ai.rs`, `crates/assistant`, `crates/answer-check`
and `crates/model-runner`; summaries, suggestions and requests are in `src-tauri/src/ai/work.rs`, `crates/suggest` and
`crates/core/src/assist.rs`. The model runs in a separate, locked-down process.

Speech is turned into text the same way, in `nearfold-speech-host`, for requests by voice and for recordings (D-26). The only
code that opens a connection is `crates/model-download`: a model the person asked for, and the check for a newer version.

Checking that a citation exists does not prove that it supports the claim. QLT-04 measures that part.

![Ask My Files](diagrams/07-ask-my-files.png)

## 8. Moving and renaming files (stage 4, built and switched on)

The log entry is written before each file is touched, so a forced stop can be understood at restart.

![File operation states](diagrams/08-file-operation-states.png)

## 9. Order of work

![Stages](diagrams/09-stages.png)
