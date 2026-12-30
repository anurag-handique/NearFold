# Working as several teams

Six areas of ownership. One person can hold several of them; the boundaries still help, because each
area can be planned, reviewed and tested on its own.

| Code | Team | Owns |
|---|---|---|
| CORE | Core and indexing | Database, scanner, rescan, hashing, search engine, job queue, Windows and Linux adapters |
| UI | Interface | Screens, navigation, states, accessibility, themes |
| DOCS | Documents | Text extraction, OCR, archives, content index, source references |
| AI | Local AI and voice | Model manager, semantic search, grounded answers, summaries, voice |
| SAFE | Safety and privacy | Policy layer, command validation, file operations and undo, threat model |
| QA | Quality and release | Test corpora, benchmarks, automated checks, licences, packaging |

Folder ownership is in [STRUCTURE.md](STRUCTURE.md). Feature ownership is in the workbook.

## What can run in parallel

| Stage | CORE | UI | SAFE | QA | DOCS | AI |
|---|---|---|---|---|---|---|
| 0 | Workspace and shell | Review contract, sketch screens | Review contract and threat model | Checks, Linux machine, corpora | Collect sample files | |
| 1a | Database, scanner, rescan, search | Build the frame against the contract types | Policy, exclusions, logs, index reset | Test scan and rescan | Benchmark PDF and OCR engines | |
| 1b | Fix what real use shows | All first screens | Command layer and permissions | Accessibility and screen tests | Design worker messages | |
| 1c | Duplicates, storage, rebuild | Storage and duplicate screens | Review the traffic capture | Benchmarks, installers, recovery | Prototype worker | |
| 2 | Job queue | Content results and preview | Review the worker limits | Hostile-file tests | All extraction and content search | Benchmark small models |
| 3 on | See the workbook | | | | | |

Test data may be used in tests and in local development of a screen. It must never be shipped or shown
as if it were real.

## Handovers between teams

| From | To | What is handed over |
|---|---|---|
| CORE | UI | Commands and events in [CONTRACTS.md](CONTRACTS.md), with generated TypeScript types |
| SAFE | CORE, UI | Policy rules, and which actions need approval |
| DOCS | CORE | Worker messages, and text with source positions |
| CORE | AI | Search that returns passages with stable IDs |
| AI | SAFE | Proposed tool calls, never direct actions |
| Everyone | QA | A test that shows the "done when" line in the workbook is true |

## Rules

1. Agree the contract first. A change to `CONTRACTS.md`, `schema.sql` or the worker messages needs a
   review from both sides.
2. One feature per branch, named after its ID, for example `idx-07-incremental-rescan`.
3. Keep `main` releasable. Every merge passes formatting, lint, type checks and tests.
4. Released migrations are never edited. Add a new one.
5. SAFE reviews anything that touches the policy layer, the command layer or a user's files.
6. A new package needs an entry in `DEPENDENCIES.md` in the same change.
7. A stage starts only after the previous stage gate is signed off in the workbook. Research and
   benchmarks may start earlier.

## Done means

It works with real files, handles errors and denied permissions, keeps the window responsive, has
tests that match its risk, works offline, leaks no document contents, explains itself on screen, is
documented, and has reviewed licences.
