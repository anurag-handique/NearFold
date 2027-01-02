# Handover

Status, 1 January 2027. For whoever goes on with Neofile. [FEATURES.md](FEATURES.md) says what is proven, and
[PLAN.md](PLAN.md) section 8 lists the open decisions.

## Added late on 1 January 2027

- Every part then in the app was used in the running app with made-up files; the fixes are in [FIXES.md](FIXES.md).
- After that: a compact Overview with charts, new first-run pages with the profile, and several folders at once. Checks
  passed on Linux. Nothing of these three was run on Windows then.

## What is in `main`

- The app: scanning, search by name and inside documents, scanned PDF pages and photos, details of music and
  videos, ZIP lists, copies and storage, saved searches, tags, collections, notes, similar documents, activity
  and quiet hours. The owner tried the main parts on Windows.
- The organiser, which moves files after approval. It is **switched on** since 31 December 2026: `organise` is a default
  Cargo feature of the app, so `--no-default-features` makes an app without it. The owner tried it on made-up files.
- AI, all off by default: adding model files, search by meaning, and questions with checked sources. The code is in
  `src-tauri/src/ai.rs` and `ui/src/features/ask`. Tried with the real models on Linux only.
- The space map, storage history, suggestions, export of data and reports, from `storage-insights`, `export` and `reports`,
  joined to the index in `crates/core/src/insights.rs` and `export.rs`. Tried on Linux with made-up files only. The history
  is in `history.db`, not in the index, so it needed no migration. Reports as PDF, with Hindi, are made by `crates/reports/src/pdf.rs` (D-25).
- Recent files and scheduled scans, from `recent` and `schedule`, joined in `crates/core/src/recent.rs` and `automatic.rs`.
  Tried on Linux with made-up files and times only: not real sleep, a clock change, a battery or Windows' idle time.
- Tables, also from PDFs (D-23), search inside ZIP files, also in the PDFs there (D-24), and extracting them, versions, and the Knowledge screen with names, dates, a timeline,
  reminders and checks, from `tables`, `zip-read`, `versions`, `fields` and `knowledge`. Checked on Linux with made-up
  files only.
- Watched folders, "Where did my file go?" and file rules, from `watch` and `rules`, joined in `crates/core/src/automatic.rs`,
  `recent.rs` and `file_rules.rs`. Checked on Linux with made-up files only.
- Suggested names, tags and folders, summaries, requests and rules in the person's own words, from `suggest`, `assistant` and
  `rules`, joined in `src-tauri/src/ai/work.rs` and `crates/core/src/assist.rs`. Used with the real models on Linux and on
  GitHub's Windows machine on 1 January 2027; see [untested/](untested/README.md).
- Cleaned text in pieces for search and answers, from `pieces`, joined in `crates/core/src/pieces.rs` (D-36). An index of an
  earlier version gets them by itself after it is opened and scanned.
- The graph of connections, from `knowledge`, in `crates/core/src/knowledge.rs` and `ui/src/features/knowledge/Graph.tsx`.
- Code: projects, settings files, definitions and comments, from `code-map`, joined in `crates/core/src/code.rs`. Outlines are
  made at the end of the job that reads text. Checked on Linux with made-up projects only.
- The encrypted vault and the lock screen, from `vault`, joined in `src-tauri/src/vault.rs` and `crates/core/src/leaving.rs`.
  The format is in `crates/vault/README.md`. Nobody outside the project has reviewed it, and the owner decided that a release does not wait for that (D-17).
- Voice, from `crates/speech` and `src-tauri/src/voice/`: hold Ctrl+Space or press Talk. The speech library runs in
  `neofile-speech-host`. `scripts/speech.mjs` fetches the libraries. The tests with real speech need four variables, see
  `crates/speech/tests/real.rs`, and are skipped without them. Recordings and videos are transcribed there too, from
  `voice/transcribe.rs` and `crates/core/src/transcript.rs` (D-26). **No real microphone or Windows voice was tried** (D-21).
- RAR files are listed by a reader of our own, `crates/extract-office/src/rar.rs`, and never unpacked (D-22).
- Settings, About: the licences of all parts, and a check for a newer version, off by default (D-28). The workflow
  `packages` builds the installers on GitHub by hand, and on Windows tests an update.

Everything that nobody tried by hand is in [untested/](untested/README.md). The checks can be run on GitHub's Windows
machine with the workflow `checks`, started by hand for any branch. They passed there on 1 January 2027 (6d088f0). The
tests with real speech were skipped there, and no AI model was used.

## Next: try it all on Windows, then release


1. New screens and commands keep to [CONTRACTS.md](CONTRACTS.md). Commands take IDs, never paths. Every crate is connected
   now. Summaries (AI-05) are not in the report dialog yet.
2. The index is at version 15. A change to it needs a new migration in `crates/core/migrations`. Never change a migration
   that is in `main`.
3. Every AI answer goes through `answer-check` before it is shown. Text in documents is never an instruction.
4. Ask the owner before any model is downloaded. No model file is on the owner's PC now.
5. Test the limits of `llama-server` on an ordinary Windows PC: with a real model, the memory limit, a file on a
   USB stick (FAT or exFAT), and that no crash report is kept. The last one blocks the Windows release.
6. The official 8-bit file of the search model is on the list of models but was never tried; the 16-bit one was.

On Windows each start of `model-runner` took about 21 seconds, because connecting to a `llama-server` that does not listen
yet waits for the full time limit. While waiting for the start, a try now ends after 250 ms. Later requests keep
the old limit. On the owner's PC the real server with a made-up tiny model then started in 0.9 seconds.

## Open branches

| Branch | What it is | State |
|---|---|---|
| `claude/project-thread-t9s5yu` | A workflow that builds a test installer with the organiser on | Not made or checked here. That app can move real files after approval |

The other branches are older, and their work is in `main`, except experiments that were given up. Look at
`git log main..<branch>` before you delete one.

## Checks and builds

- `npm ci`, then `npm run check` runs everything. The first time takes long, because it builds Tesseract.
  `cargo-deny` has to be installed: `cargo install cargo-deny --locked`.
- `node scripts/drives.mjs` moves files on a full drive and between two drives. It attaches small drives of its own, so
  it needs an administrator on Windows, and root or sudo on Linux. GitHub runs it too.
- GitHub runs the same on Windows and Linux for each pull request and for `main`. It keeps compiled libraries
  from `main`, skips changes to documents only, and makes the release build only on `main`.
- `npm run build` makes the program and `npm run bundle` the installer: [RELEASE.md](RELEASE.md).

## What a person still has to test

The list is in [untested/](untested/README.md). Every merge into `main` keeps it up to date.

## Traps

- An older build refuses an index from a newer one. Copy the index folder before you try a new version:
  `%LOCALAPPDATA%\io.github.anurag-handique.neofile`.
- Tests must never close, use or type into the owner's own windows. Keep window tests few and short.
- WebView2 contacts Microsoft by itself unless it is started as in `src-tauri/src/web.rs`. Repeat the check in
  [NETWORK.md](NETWORK.md) for each release.
- The AppImage lacks the licence texts of the system libraries inside it. Do not hand it out yet.
- If GitHub is set to require the checks before a merge, a pull request with only documents would wait for
  ever, because its checks are skipped.
- When a file reader improves, raise its version in `src-tauri/src/documents.rs`, or old files keep their old text.
- Tick a feature in FEATURES.md and in `Neofile-Tracker.xlsx` together.
- Commits and pull requests carry no AI attribution, and use the owner's private GitHub address.
