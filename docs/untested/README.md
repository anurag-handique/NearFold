# What is not tested yet

Status, 31 December 2026. Each file here is one part of the app that is in `main`, but that nobody has tried by hand on an
ordinary PC, or where a known test is missing. Automated tests are not enough to tick a line.

1. Open the files in order, and start with the first one.
2. Tick what works by changing `[ ]` to `[x]`, and write the date and the PC under "What happened".
3. If something fails, leave it open and write what happened.

Each merge into `main` adds its lines here. What a feature must do is in [FEATURES.md](../FEATURES.md).

Testing with an AI agent? Start with [the hand-over](00-antigravity-handover.md). Its results go in one file, not in these.

## Get the app on Windows

    git pull
    npm ci
    npm run build
    node scripts/readers.mjs target/release

The app is then `target/release/nearfold.exe`. Use copies or made-up files.

| Part | Things to try at first |
|---|---|
| [First start](01-first-start.md) | 5 |
| [Storage](02-storage.md) | 3 |
| [Export and reports](03-export-and-reports.md) | 2 |
| [Recent files and private folders](04-recent-files.md) | 2 |
| [Scheduled scans](05-scheduled-scans.md) | 3 |
| [Tables](06-tables.md) | 2 |
| [ZIP files](07-zip-files.md) | 6 |
| [Versions](08-versions.md) | 2 |
| [Names, dates and links](09-names-dates-links.md) | 8 |
| [AI on Windows](10-ai.md) | 5 |
| [Installer](11-installer.md) | 7 |
| [Organiser](12-organiser.md) | 1 |
| [Linux](13-linux.md) | 1 |
| [Details pane](14-details-pane.md) | 1 |
| [Error and waiting screens](15-error-screens.md) | 5 |

## Merged on 31 December 2026 without a trial build

The owner chose to merge two branches without trying a Windows build, and to test the parts one by one later. GitHub's
checks were skipped for both.

- First: storage insights, export, reports, scheduled scans and recent files. Linux checks and Windows tests were reported
  as passed on the branch.
- Second: tables, ZIP files, versions, and names and dates. Linux checks were reported as passed. **No test of these ran
  on Windows**, and none on real documents.

## Built but not connected to the app

Nobody can try these in the app yet: `code-map`, `suggest`, `rules` and `watch`, the graph of
connections (KNW-05), and in `assistant` the summaries and the list of actions. Add a file here when one is connected.

## Tried by hand

- 31 December 2026, the owner's Windows PC, with a build from before the organiser and AI: a file that is only online in
  OneDrive was not downloaded, and Narrator read the app correctly. Narrator has not been tried on the newer screens.
