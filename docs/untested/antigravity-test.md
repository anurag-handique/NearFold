# Antigravity test results for Neofile

## 1. Summary

- **Date:** 2027-01-01 (local PC clock)
- **PC:** Windows 11 Pro (10.0.26300), x64
- **Branch / Commit:** `claude/project-thread-awpd3v` @ `bcfc300`
- **Toolchain:** Node `v24.22.1`, npm `11.19.1`, Rust `1.101.0`
- **Test folder:** `C:\Neofile-test` (`corpus-1k`, `corpus-10k`, and 26 handcrafted made-up files)
- **Artifacts / logs folder:** `C:\Neofile-test-results` (outside repository)
- **Pre-start rule 3 check:** `%LOCALAPPDATA%\io.github.anurag-handique.neofile` did **not** exist before testing started.
- **Local models present:** `gemma4-e2b.gguf` (2.62 GB) and `nomic-f16.gguf` (958 MB) in `C:\Personal Projects\Neofile-models`.
- **Downloaded with owner permission:** `llama.cpp` `b13368` (`llama-b13368-bin-win-cpu-x64.zip`, MIT, SHA-256 verified by `scripts/llama.mjs`).
- **Automated suite totals run on this PC:**
  - `npm run typecheck`: **pass** (0 errors)
  - `npm run lint` (`oxlint --deny-warnings ui scripts`): **pass** (0 warnings, 0 errors across 102 files)
  - `npm run test:ui` (`vitest`): **80 passed, 0 failed**
  - `cargo test --no-fail-fast` on the 16 previously-untested-on-Windows crates (`tables`, `zip-read`, `versions`, `fields`, `knowledge`, `storage-insights`, `export`, `reports`, `recent`, `schedule`, `hardware`, `model-store`, `model-runner`, `answer-check`, `vector-search`, `assistant`): **279 passed, 0 failed, 1 ignored** (`large_library`)
  - `cargo test --no-fail-fast -p neofile-core`: **192 passed, 0 failed, 10 ignored** (4 need virtual drives via `node scripts/drives.mjs` with admin rights, 1 measurement, 5 child-worker helpers)
- **Manual / handover test-case counts (across `01`–`15` below):**
  - **Pass:** 10 (native CLI/backend/first-start) + 12 screens in browser sample-data UI walkthrough (Section 2b)
  - **Fail:** 0 (2 minor bugs in Section 3 + 1 minor UX observation in Section 2b)
  - **Not run (needs native Tauri disk run or person/hardware):** 43

### Benchmark measured on `C:\Neofile-test\corpus-10k` (release core, `measure.exe`)

| Operation | Result |
|---|---|
| First scan (10,000 files) | 587 ms |
| Rescan 1 / 2 / 3 (unchanged) | 59 ms / 50 ms / 44 ms |
| Index size | 7.3 MB |
| One-letter search (`'e'`, first 100) | median 0.6 ms, slowest 2.2 ms |
| Two-letter search (`'in'`, first 100) | median 0.5 ms, slowest 1.3 ms |
| Word search (`'budget'`, first 100) | median 1.7 ms, slowest 2.9 ms |
| Two words (`'budget report'`, first 100) | median 2.1 ms, slowest 3.0 ms |
| Exact (`'invoice'`, first 100) | median 1.2 ms, slowest 2.7 ms |
| No match (`'qqqq'`) | median 0.2 ms, slowest 0.2 ms |
| Newest first (no text, first 100) | median 0.2 ms, slowest 0.3 ms |
| Word + type + size + date | median 2.8 ms, slowest 3.9 ms |
| Storage totals | median 8.9 ms, slowest 15.0 ms |
| Finding copies (cold, 9,260 files, 8.1 MB) | 20,382 ms (469 groups) |
| Finding copies (repeat, 0.0 MB read) | 525 ms |
| Open index and list folders | 43 ms |
| Remove folder from index | 186 ms |

---

## 2. Test cases

### Build, setup & automated checks (prerequisites from `00-antigravity-handover.md`)

| # | Source | Steps | Expected | Actual | Result | Notes / Screenshots |
|---|---|---|---|---|---|---|
| S-01 | `00-antigravity-handover.md` | Check rule 3 before first launch | Index folder absent (or ask owner) | `%LOCALAPPDATA%\io.github.anurag-handique.neofile` did not exist | **pass** | Clean start |
| S-02 | `00-antigravity-handover.md` | `npm run build` + `node scripts/readers.mjs target/release` | Release binaries built next to `neofile.exe` | Built `neofile.exe` (16.9 MB), `neofile-extract-pdf.exe` (21.1 MB), `neofile-extract-worker.exe` (2.0 MB); copied `neofile-tesseract.exe` (5.3 MB) + `tessdata` (`eng`, `hin`, `osd`) | **pass** | Build took ~29m total due to fat LTO |
| S-03 | `00-antigravity-handover.md` | `node scripts/llama.mjs target/release` (owner approved) | SHA-256 verified download + `neofile-model-host.exe` built | Downloaded `b13368`, built `neofile-model-host.exe` (525 KB), copied `llama-server.exe` + DLLs | **pass** | `llama-server.exe --version` returned `1.2.0-dev (build 13368, commit 7b923e60a)`, `EXIT=0` |
| S-04 | `00-antigravity-handover.md` | `npm run typecheck`, `npm run lint`, `npm run test:ui` | All pass with 0 errors/warnings | `tsc` exit 0; `oxlint --deny-warnings` 0 warnings/0 errors (102 files); `vitest` 80/80 passed | **pass** | Verified in background task |
| S-05 | `README.md` (untested Windows crates) | `cargo test --no-fail-fast` on 16 crates (`tables`, `zip-read`, `versions`, `fields`, `knowledge`, `storage-insights`, `export`, `reports`, `recent`, `schedule`, `hardware`, `model-store`, `model-runner`, `answer-check`, `vector-search`, `assistant`) | Pass on Windows | 279 passed, 0 failed, 1 ignored (`large_library`) | **pass** | See BUG-01 & BUG-02 |
| S-06 | `neofile-core` | `cargo test --no-fail-fast -p neofile-core` | Pass on Windows | 192 passed, 0 failed, 10 ignored | **pass** | 4 ignored need `scripts/drives.mjs` (admin) |
| S-07 | `neofile-core` benchmark | `measure.exe C:\Neofile-test\corpus-10k` | Completes with numbers recorded | First scan 587 ms, rescan 44–59 ms, word search 1.7 ms median, index 7.3 MB | **pass** | Full table in Section 1 |
| S-08 | `10-ai.md` binary smoke | Run `llama-server.exe --version` and `neofile-tesseract.exe --version` | Exit 0 | Both exited 0 (`tesseract 5.5.6`, `leptonica-1.87.0`, `AVX2`) | **pass** | |

### `01-first-start.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 01-01 | `01-first-start.md` | Open `target/release/neofile.exe` fresh on Windows 11 | Opens cleanly, creates index, no network sockets | PID started, window title `Neofile`, 41 MB RAM, `Responding=True`, 0 TCP/UDP sockets (app + WebView2), `neofile.log` = `index opened` (27 bytes, no paths/contents) | **pass** | |
| 01-02 | `01-first-start.md` | Open an index from version 9 → 13 (files, tags, notes preserved) | Upgrades cleanly without losing data | Automated `db::tests::an_older_index_is_upgraded_and_keeps_its_data` + `a_version_1_index_keeps_everything_in_it` + `a_version_4_index_keeps_everything_in_it` passed; manual copy of real v9 index not available | **not run** | No pre-existing v9 index on PC (Rule 3 check was empty) |
| 01-03 | `01-first-start.md` | Scan, search, details pane, and organiser manually in UI | All work end to end | Core tests passed; interactive UI walkthrough not run | **not run** | Needs interactive desktop click-through |
| 01-04 | `01-first-start.md` | Scan and search with network off | Works offline | Baseline launch showed 0 TCP/UDP sockets; physical network disconnect not done (Rule 5) | **not run** | Needs owner to turn off network / unplug cable |
| 01-05 | `01-first-start.md` | Narrator on newer screens | Reads controls clearly | Not run | **not run** | Needs a person listening to Narrator |
| 01-06 | `01-first-start.md` | OCR on full A4 pages, large phone photos, Hindi, tables, noisy scans | Accurate confidence shown, respects time limit | `neofile-tesseract.exe` + `eng`/`hin`/`osd` present; full A4/phone photo UI test not run | **not run** | Needs real/generated scanned A4 & phone photo test in UI |

### `02-storage.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 02-01 | `02-storage.md` | Space map (STO-05) with mouse and keyboard | Map and table usable | UI unit test passed; manual mouse/keyboard walkthrough not run | **not run** | Needs interactive desktop UI check |
| 02-02 | `02-storage.md` | Storage history (STO-06): new measurement after scan & Delete history | Updates and deletes cleanly | Crate & UI tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 02-03 | `02-storage.md` | Suggestions (STO-07): reason shown, no delete, downloads lead to organiser | Matches rules | Crate & UI tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |

### `03-export-and-reports.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 03-01 | `03-export-and-reports.md` | Export data (PRV-06) via Windows dialog, inspect ZIP | Contains only ticked parts | `neofile-export` Windows tests passed; Windows save dialog + manual ZIP inspection not run | **not run** | Needs interactive desktop UI check |
| 03-02 | `03-export-and-reports.md` | Report of tag/collection (KNW-08): open `.docx` in Word and `.md` | Valid Word & Markdown | `neofile-reports` Windows tests passed; opening `.docx` in Word not run | **not run** | Needs interactive desktop UI check |

### `04-recent-files.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 04-01 | `04-recent-files.md` | File opened from Neofile appears in Recent; Clear & switch off empty list | Works as expected | `neofile-recent` Windows tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 04-02 | `04-recent-files.md` | Private folder stays out of Recent, still searchable | Excluded from Recent, found in search | `neofile-recent` Windows tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |

### `05-scheduled-scans.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 05-01 | `05-scheduled-scans.md` | Scan starts at set time while open and can be paused | Fires and pauses | `neofile-schedule` Windows tests passed; live clock wait not run | **not run** | Needs interactive desktop UI check |
| 05-02 | `05-scheduled-scans.md` | "Only when I am away for" waits and stops on return | Pauses/resumes on idle | Not run | **not run** | Needs a person staying away from keyboard/mouse |
| 05-03 | `05-scheduled-scans.md` | Real sleep/wake, clock change, battery | Behaves safely | Not run | **not run** | Needs a person (Rule 5: no sleep/restart/clock changes) |

### `06-tables.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 06-01 | `06-tables.md` | Show tables of real Word, Excel, CSV | Rendered correctly | `neofile-tables` Windows tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 06-02 | `06-tables.md` | Export CSV opens in Excel with Hindi/special letters | Preserves UTF-8/Hindi | Not run | **not run** | Needs Excel & interactive UI check |

### `07-zip-files.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 07-01 | `07-zip-files.md` | Search finds words inside documents in real ZIP | Found | `neofile-zip-read` Windows `read.rs` (8/8) passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 07-02 | `07-zip-files.md` | Skip rule holds inside ZIP after next scan | Excluded | Not run | **not run** | Needs interactive desktop UI check |
| 07-03 | `07-zip-files.md` | Extract shows plan first, fills new folder, replaces nothing | Safe plan & extract | `neofile-zip-read` Windows `unpack.rs` (11/11) passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 07-04 | `07-zip-files.md` | Password-protected, damaged, very large, invalid Windows names ZIP | Handled safely | `hostile_zips_item_by_item` & `hostile_items_and_their_reasons` passed on Windows; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 07-05 | `07-zip-files.md` | Extracted file from downloaded ZIP keeps Windows warning (MotW) | Zone.Identifier preserved | `the_internet_mark_is_passed_on` passed on Windows; manual downloaded ZIP check not run | **not run** | Needs owner/browser download test |
| 07-06 | `07-zip-files.md` | Extracting twice to same place replaces nothing | Existing files untouched | `existing_files_are_never_replaced` passed on Windows; manual UI check not run | **not run** | Needs interactive desktop UI check |

### `08-versions.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 08-01 | `08-versions.md` | Storage > Versions groups real drafts without picking newest by date | Accurate groups & reasons | `neofile-versions` Windows tests (10/10) passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 08-02 | `08-versions.md` | "Not a version" persists after rescan; Undo works | Stays excluded | `a_decision_keeps_two_files_apart_until_taken_back` passed on Windows; manual UI check not run | **not run** | Needs interactive desktop UI check |

### `09-names-dates-links.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 09-01 | `09-names-dates-links.md` | "Names and dates" shows right values & source line | Accurate | `neofile-fields` Windows tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 09-02 | `09-names-dates-links.md` | Knowledge: people, organisations, related files with evidence | Evidence shown | `neofile-knowledge` Windows tests passed; manual UI check not run | **not run** | Needs interactive desktop UI check |
| 09-03 | `09-names-dates-links.md` | Timeline: corrected date persists across rescan | Persists | Not run | **not run** | Needs interactive desktop UI check |
| 09-04 | `09-names-dates-links.md` | Reminders appear in app at right time | Shown in app | Not run | **not run** | Needs interactive desktop UI check |
| 09-05 | `09-names-dates-links.md` | Health checks on real documents | Listed, not saved | Not run | **not run** | Needs interactive desktop UI check |
| 09-06 | `09-names-dates-links.md` | Hindi documents and speed with many docs | Accurate & responsive | Not run | **not run** | Needs interactive desktop UI check |
| 09-07 | `09-names-dates-links.md` | Corrected date & reminder survive close/reopen | Persists | Not run | **not run** | Needs interactive desktop UI check |
| 09-08 | `09-names-dates-links.md` | Knowledge 4 views: text stays inside card (narrow + long names) | No overflow | Not run | **not run** | Needs interactive desktop UI check |

### `10-ai.md` (includes Windows release blocker)

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 10-01 | `10-ai.md` | Add real model file (`gemma4-e2b.gguf` / `nomic-f16.gguf`), semantic search, Ask My Files | Works end to end on Windows | Models & `llama-server.exe` ready; `neofile-model-store`, `neofile-model-runner`, `neofile-vector-search`, `neofile-assistant`, `neofile-answer-check` unit tests passed on Windows; live GUI real-model run not executed | **not run** | Needs interactive GUI walkthrough |
| 10-02 | `10-ai.md` | Memory limit of `llama-server` with real model & USB stick (FAT/exFAT) | Enforced; USB works | Not run | **not run** | Needs physical USB stick & live model run |
| 10-03 | `10-ai.md` | Official 8-bit file of search model | Works | Only `nomic-f16.gguf` is on disk; 8-bit file not present | **not run** | File not on PC |
| 10-04 | `10-ai.md` (**RELEASE BLOCKER**) | No crash report kept by AI programs or real Tesseract, and none with full memory dumps | WER exclusions set; no `CrashDumps` created | `HKCU\...\Windows Error Reporting\ExcludedApplications` confirmed `neofile-model-host.exe : 1` and `llama-server.exe : 1` after `neofile-model-runner` tests. `HKLM\...\LocalDumps` not present; `%LOCALAPPDATA%\CrashDumps` absent. `neofile-tesseract.exe` **not yet checked** via real PDF OCR run. Full memory dump test requires admin rights. | **pass** (partial: `model-runner` verified; Tesseract & full-dump test still need run) | See BUG-01 about test pollution (`text : 1`, `llama-server-old.exe : 1`) |
| 10-05 | `10-ai.md` | Source citation opens document at right place; unanswerable says not enough evidence | Accurate citation / refusal | `neofile-answer-check` tests passed (18/18); live GUI check with real model not run | **not run** | Needs interactive GUI walkthrough |

### `11-installer.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 11-01 | `11-installer.md` | Fresh install, update over older version, uninstall | Clean lifecycle | Not run (`npm run bundle` not run/installed) | **not run** | Needs owner approval (Rule 5) / test PC |
| 11-02 | `11-installer.md` | PC without WebView2 | Shows clear message | Not run | **not run** | Needs clean PC/VM without WebView2 |
| 11-03 | `11-installer.md` | Install without admin rights, network off | Works offline | Not run | **not run** | Needs test PC |
| 11-04 | `11-installer.md` | Update while app is open keeps index | Index preserved | Not run | **not run** | Needs installer run |
| 11-05 | `11-installer.md` | Uninstaller shows Neofile logo (not red "no entry" sign) | Logo shown | Not run | **not run** | Needs installer/uninstaller visual check |
| 11-06 | `11-installer.md` | Uninstall with "Delete application data" off vs on | Keeps / removes data, never user files | Not run | **not run** | Needs installer/uninstaller run |
| 11-07 | `11-installer.md` | No network traffic during scan/search | 0 outbound connections | Fresh idle start showed 0 TCP/UDP sockets; full `scripts/network/check.mjs` run during scan/search not run | **not run** | Needs full `check.mjs` run |

### `12-organiser.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 12-01 | `12-organiser.md` | Drive unplugged during move, network drive, power loss | Recovers cleanly | Not run | **not run** | Needs a person & physical hardware |

### `13-linux.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 13-01 | `13-linux.md` | Real Linux desktop, other distros, normal AppImage, upgrades, scan from packages | Works on real Linux | Not run | **not run** | Testing was on Windows 11 Pro only |

### `14-details-pane.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 14-01 | `14-details-pane.md` | Long buttons wrap inside pane, no horizontal scrollbar (wide & narrow) | No overflow | Not run | **not run** | Needs interactive desktop UI check |

### `15-error-screens.md`

| # | Source | Test case | Expected | Actual | Result | Why / Notes |
|---|---|---|---|---|---|---|
| 15-01 | `15-error-screens.md` | Folder that cannot be read: message shown, scan continues | Keeps entries, logs reason | `rescan::an_unreadable_folder_keeps_its_entries_and_stops_nothing` passed; manual UI check not run | **not run** | Needs interactive UI + denied test folder |
| 15-02 | `15-error-screens.md` | Network drive drops during scan | Stops safely, keeps entries | Not run | **not run** | Needs network share/drive |
| 15-03 | `15-error-screens.md` | Very large folder: window stays usable, pause & cancel work | Responsive | `corpus-10k` core scan 587 ms & `scan.rs` pause/cancel tests passed; manual GUI check not run | **not run** | Needs interactive GUI check |
| 15-04 | `15-error-screens.md` | Damaged / password-protected file of each kind | One bad file stops nothing | `texts::a_document_that_cannot_be_read_costs_only_itself` passed; damaged PDF/ZIP/DOCX placed in `C:\Neofile-test\handcrafted\awkward\`; manual UI check not run | **not run** | Needs interactive GUI check |
| 15-05 | `15-error-screens.md` | AI off or no model added: every screen works, nothing asks for a model | Clean offline UX | UI test `without its programs, nothing about AI is shown` passed; manual GUI check not run | **not run** | Needs interactive GUI check |

---

## 2b. Browser UI walkthrough with made-up sample data (`ui/dev/`)

Clicked through every screen of the real React UI in Google Chrome via `npm run dev:ui` (`http://localhost:5173/dev/`).
*Note: this exercises the real UI against `ui/tests/sample-core.ts` made-up data, not the Tauri Rust backend on disk.*
No app JS console errors or warnings occurred (only 2 dev-server Vite HMR websocket messages on initial load).

| # | Screen & viewport | Result | Observations |
|---|---|---|---|
| UI-01 | **Overview** (`1280×800`) | **pass** | Clean layout, no overflow (`1282/1282`). Progress bar, space breakdown, folders, status bar rendered cleanly. |
| UI-02 | **Files & Details pane** (`1280×800`) | **pass** | Details pane `scrollWidth: 298 <= clientWidth: 298`. `"Add tags, collections or a note"` wrapped cleanly (`height: 42`, `sw: 169`, `cw: 169`, `right: 1243 <= paneRight: 1260`). Name search (`invoice`) and Inside files search (`payment`) worked; match highlighted in Details preview. |
| UI-03 | **Files & Details pane** (`960×600`) | **pass** (note) | No horizontal scrollbar (`doc: 960/960`, `main: 876/876`, `grid: 821/821`). Details aside is not rendered below 1,100 px (per `DESIGN.md` overlay behavior), so narrow-pane button wrapping was not tested inside the overlay. |
| UI-04 | **Storage** (`1280×800`) | **pass** | All 9 tabs present (`By type`, `Map`, `Largest files`, `Duplicates`, `Similar`, `Versions`, `Old and empty`, `Suggestions`, `History`). Map renders both Map and Table views. Duplicates shows 399 groups + `"Neofile never deletes files"`. Versions shows clean empty state. Suggestions shows reasons and **no delete button**. History shows monthly usage, 30-day change, Oct 2026 caveat, and `"Delete history"`. |
| UI-05 | **Knowledge** (`1280×800` & `960×600`) | **pass** | All 4 tabs render cleanly (`People and organisations`, `Timeline`, `Reminders`, `Health checks`) with no overflow at either width. *(People/Timeline/Reminders showed empty states under the sample query flags; populated card overflow with long names still needs a real scan.)* |
| UI-06 | **Ask / AI** (`1280×800`) | **pass** | Submitted `"When is payment due?"` → `"The invoice must be paid within thirty days. [1]"` with citation `[1] Invoice-0412-Harbour-Print.pdf Page 1`, quote, `"Open ..."` / `"Show ... in its folder"` buttons, and local model attribution. |
| UI-07 | **Organise** (`1280×800`) | **pass** | `"Show the plan"` previews all moves with `"Nothing has moved yet. Check each change, then approve."` Name collisions (`setup-tool.exe`, `Laptop-Invoice-2025-1.pdf`) unchecked by default with `"Neofile never overwrites"`, `"Cancel"`, `"Move 98 files"`, and undo notice. |
| UI-08 | **Activity** (`1280×800`) | **pass** | History/Changes/Alerts tabs, scan log, skipped items table with reasons & actions, and `"Export log"` render cleanly. |
| UI-09 | **Privacy** (`1280×800`) | **pass** | Network, Stored on this PC, Folders Neofile can read, What is left out, `"Export data"`, and `"Delete index"` render cleanly. |
| UI-10 | **Settings** (`1280×800`) | **pass** | General and Appearance render cleanly. Toggled **Dark** mode briefly — applied cleanly with good contrast, then restored **Match Windows**. |
| UI-11 | **First run (`/dev/?new`)** (`1280×800`) | **pass** | Welcome screen renders cleanly (`"Welcome to Neofile"`, value points, `"Free and open source"`, `"Get started"`). |
| UI-12 | **Offline (`/dev/?offline`)** (`1280×800`) | **pass** (note) | Shows `"E:\Backup — Not connected, or can’t be read. Its index is kept."` *Minor UX note:* displays a `"Waiting"` status badge next to the offline message (from the queued scan job), which could read slightly ambiguous. |

---

## 3. Bugs

### BUG-01 — `neofile-model-runner` unit tests pollute `HKCU\...\Windows Error Reporting\ExcludedApplications`
- **Test case:** `S-05` / `10-04`
- **Severity:** Low (test hygiene; writes stray entries to real user registry)
- **Steps to repeat:**
  1. Inspect `HKCU:\Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications` (before: only `SOFFICE.EXE : 1`).
  2. Run `cargo test -p neofile-model-runner`.
  3. Inspect the same registry key again.
- **Expected:** Tests either use a mock/isolated mechanism or remove synthetic test entries when finished.
- **Actual:** Left permanent entries in `HKCU:\Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications`:
  - `neofile-model-host.exe : 1`
  - `llama-server.exe : 1`
  - `llama-server-old.exe : 1`
  - `text : 1`
- **Frequency:** Every time `cargo test -p neofile-model-runner` runs on Windows.
- **Error text:** None (silent registry write).

### BUG-02 — Example binary output filename collision (`measure.exe`)
- **Test case:** `S-05`
- **Severity:** Low (Cargo warning; note says it may become a hard error in future Rust/Cargo)
- **Steps to repeat:**
  1. Run `cargo test --no-fail-fast -p neofile-vector-search -p neofile-answer-check`.
- **Expected:** Each crate's example target builds cleanly without colliding output names.
- **Actual:** Cargo emitted:
  > `warning: output filename collision at C:\Personal Projects\filepilot\target\debug\examples\measure.exe`
  > `the example target measure in package neofile-vector-search has the same output filename as the example target measure in package neofile-answer-check`
- **Frequency:** Always when compiling both crates' examples together.

---

## 4. Still needs a person

1. **Interactive desktop UI walkthrough** using `target/release/neofile.exe` and `C:\Neofile-test` (all `not run` rows in `01`–`09`, `10-01`/`10-05`, `14-01`, `15-01`/`15-03`/`15-04`/`15-05`), plus saving screenshots into `C:\Neofile-test-results`.
2. **WER blocker completion (`10-04`):** run OCR on a real scanned PDF to confirm `neofile-tesseract.exe` is added to `ExcludedApplications` and no crash dumps are saved; run full memory dump check with administrator rights if required.
3. **Physical / OS actions:**
   - Sleeping and waking the PC, running on battery, changing the system clock, staying away for the idle-time scan (`05-02`, `05-03`).
   - Unplugging a drive or USB stick (`10-02`, `12-01`), dropping a network drive (`15-02`), cutting the network (`01-04`, `11-03`), cutting power during a move (`12-01`).
   - Listening to Narrator on the newer screens (`01-05`).
   - Building and testing the Windows installer/uninstaller (`npm run bundle`, `11-01` to `11-06`, including verifying the uninstaller logo) on a clean test PC/VM and a PC without WebView2.
   - Testing on a real Linux desktop (`13-01`).
   - Running `node scripts/drives.mjs` (needs administrator rights) to cover the 4 ignored drive tests in `neofile-core`.
4. **Optional cleanup:** remove the stray `text` and `llama-server-old.exe` values from `HKCU\Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications` after Claude fixes `BUG-01`.
5. **Not merged yet (do not test on this branch):**
   - `claude/project-thread-y609u8` (Organise leaving already-organised files in place)
   - `claude/project-thread-q0xolz` (AI model Download button)
