# What is tested and what is not

Status, 1 January 2027. Most parts below were used in the running app that day, in the cloud: on Ubuntu 24.04 and, as the
installed app, on GitHub's Windows machine, with made-up files and
the real models. The notes in each file say which of the two. A ticked line worked there, and "What
happened" in each file says what was tried. The open lines need an ordinary PC, real documents, or a person who looks or
listens. What was wrong and is fixed is in [FIXES.md](../FIXES.md). The new Overview and first-run pages and the general
knowledge in Ask reached `main` after this round, so they have not been used this way yet.

1. Open the files in order, and start with the first one.
2. Tick what works by changing `[ ]` to `[x]`, and write the date and the PC under "What happened".
3. If something fails, leave it open and write what happened.

Each merge into `main` adds its lines here. What a feature must do is in [FEATURES.md](../FEATURES.md).

## Get the app on Windows

    git pull
    npm ci
    npm run build
    node scripts/readers.mjs target/release

The app is then `target/release/neofile.exe`. Use copies or made-up files.

| Part | Still open | Ticked |
|---|---|---|
| [First start](01-first-start.md) | 4 | 1 |
| [Storage](02-storage.md) | 4 | 0 |
| [Export and reports](03-export-and-reports.md) | 3 | 0 |
| [Recent files and private folders](04-recent-files.md) | 1 | 1 |
| [Scheduled scans](05-scheduled-scans.md) | 2 | 1 |
| [Tables](06-tables.md) | 6 | 0 |
| [ZIP files](07-zip-files.md) | 4 | 3 |
| [Versions](08-versions.md) | 1 | 1 |
| [Names, dates and links](09-names-dates-links.md) | 7 | 1 |
| [AI on Windows](10-ai.md) | 4 | 2 |
| [Installer](11-installer.md) | 7 | 1 |
| [Organiser](12-organiser.md) | 1 | 0 |
| [Linux](13-linux.md) | 3 | 0 |
| [Details pane](14-details-pane.md) | 1 | 0 |
| [Watched folders and former places](15-watched-folders.md) | 6 | 0 |
| [File rules](16-file-rules.md) | 2 | 4 |
| [Suggestions, summaries and requests](17-suggestions-and-summaries.md) | 6 | 4 |
| [Code](18-code.md) | 5 | 1 |
| [Knowledge graph](19-graph.md) | 6 | 0 |
| [Vault](20-vault.md) | 10 | 1 |
| [Voice](21-voice.md) | 15 | 1 |
| [RAR files](22-rar.md) | 5 | 1 |
| [Transcripts](23-transcripts.md) | 6 | 1 |
| [Profile, password and Windows Hello](25-profile-and-lock.md) | 11 | 0 |
| [Overview and first run](26-overview-and-first-run.md) | 6 | 0 |
| [Settings and themes](27-settings-and-themes.md) | 34 | 0 |
| [Browser habits switched off](24-browser-habits.md) | 6 | 0 |

## Merged on 31 December 2026 without a trial build

The owner chose to merge two branches without trying a Windows build, and to test the parts one by one later. GitHub's
checks were skipped for both.

- First: storage insights, export, reports, scheduled scans and recent files. Linux checks and Windows tests were reported
  as passed on the branch.
- Second: tables, ZIP files, versions, and names and dates. Linux checks were reported as passed. **No test of these ran
  on Windows**, and none on real documents.

## Tried by hand

- 31 December 2026, the owner's Windows PC, with a build from before the organiser and AI: a file that is only online in
  OneDrive was not downloaded, and Narrator read the app correctly. Narrator has not been tried on the newer screens.
