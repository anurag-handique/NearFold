# What is not tested yet

Status, 1 January 2027. All automated checks passed on GitHub's Windows machine that day, for the version with everything
listed here (6d088f0). Each file here is one part of the app that is in `main`, but that nobody has tried by hand on an
ordinary PC, or where a known test is missing. Automated tests are not enough to tick a line.

1. Open the files in order, and start with the first one.
2. Tick what works by changing `[ ]` to `[x]`, and write the date and the PC under "What happened".
3. If something fails, leave it open and write what happened.

Each merge into `main` adds its lines here. What a feature must do is in [FEATURES.md](../FEATURES.md).

## Get the app on Windows

    git pull
    npm ci
    npm run build
    node scripts/readers.mjs target/release

The app is then `target/release/nearfold.exe`. Use copies or made-up files.

| Part | Things to try at first |
|---|---|
| [First start](01-first-start.md) | 5 |
| [Storage](02-storage.md) | 4 |
| [Export and reports](03-export-and-reports.md) | 2 |
| [Recent files and private folders](04-recent-files.md) | 2 |
| [Scheduled scans](05-scheduled-scans.md) | 3 |
| [Tables](06-tables.md) | 6 |
| [ZIP files](07-zip-files.md) | 6 |
| [Versions](08-versions.md) | 2 |
| [Names, dates and links](09-names-dates-links.md) | 7 |
| [AI on Windows](10-ai.md) | 4 |
| [Installer](11-installer.md) | 8 |
| [Organiser](12-organiser.md) | 1 |
| [Linux](13-linux.md) | 2 |
| [Details pane](14-details-pane.md) | 1 |
| [Watched folders and former places](15-watched-folders.md) | 6 |
| [File rules](16-file-rules.md) | 6 |
| [Suggestions, summaries and requests](17-suggestions-and-summaries.md) | 10 |
| [Code](18-code.md) | 6 |
| [Knowledge graph](19-graph.md) | 6 |
| [Vault](20-vault.md) | 11 |
| [Voice](21-voice.md) | 11 |
| [RAR files](22-rar.md) | 6 |
| [Transcripts](23-transcripts.md) | 7 |
| [Profile, password and Windows Hello](25-profile-and-lock.md) | 10 |
| [Overview and first run](26-overview-and-first-run.md) | 6 |
| [Browser habits switched off](24-browser-habits.md) | 6 |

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
