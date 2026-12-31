# Testing hand-over for Google Antigravity

Status, 31 December 2026. This file says how to test Nearfold and in which order. The tests themselves are in the
other files in this folder. Together they are everything known to be untested by hand.

## Rules. Follow all of them.

1. **Use only made-up files and copies, in `C:\Nearfold-test`.** Never add, scan, organise or extract into a real
   folder, Documents, Downloads, Pictures, Desktop or OneDrive. What you see on the screen leaves this PC, so no real
   file name or content may be on it.
2. **Do not use Organise outside `C:\Nearfold-test`.** In `main` it makes a folder inside a folder of the same name,
   again on every run. The fix is not merged yet (see "Not merged yet" below).
3. **The app may already hold an index of real files.** Before the first start, ask the owner to close Nearfold and
   rename `%LOCALAPPDATA%\io.github.anurag-handique.nearfold`. Do not open, delete or rename it yourself.
4. **Download no AI model, tool or program without the owner's yes.** Say its name, size, licence and site first.
   Model files already on this PC are in `C:\Personal Projects\Nearfold-models`.
5. **Ask before** anything that needs administrator rights, changes a Windows setting, installs or uninstalls, or
   cuts the network. Do not restart, sleep or shut down the PC.
6. **Test, do not repair.** Report a fault and go on. Change no code unless the owner asks.
7. **Do not merge into `main`, rebase it or force-push it.** Ask the owner before any push.
8. **No AI attribution** in commits or pull requests: no co-author line and no "generated with" line. Commit as the
   owner, with their GitHub no-reply address.
9. **Never call something passed that you did not see.** Write "not tried" and why.

## Set up

In the project folder:

    git pull
    npm ci
    npm run build
    node scripts/readers.mjs target/release

The app is then `target/release/nearfold.exe`. A tool that is missing falls under rule 4. For the installer tests use
`npm run bundle` ([RELEASE.md](../RELEASE.md)). Note the commit (`git rev-parse --short HEAD`) with your results.

Make your own test files in `C:\Nearfold-test`: text, Markdown, Word, Excel, CSV, PowerPoint, PDF (with text, and
scanned), photos with text, some in Hindi, music and video, ZIP files (with a password, damaged, very large, names
Windows does not allow), copies of the same file, two or three drafts of one document, and names, dates and amounts
in the text.

## How to record a result

- In the test's own file, tick `[x]` only if it passed. Under "What happened" write the date, PC, commit and
  **passed**, **failed** or **not tried**.
- For a failure add: the steps, what you expected, what happened, and the name of the screenshot.
- Keep screenshots and logs in `C:\Nearfold-test-results`, outside the project. The repository is public: put no
  screenshot, user name or personal path into it.
- At the end write a short summary: passed, failed, not tried, and the worst faults first.

## Order

1. [First start](01-first-start.md) and [Error and waiting screens](15-error-screens.md)
2. [AI on Windows](10-ai.md). It holds a fault check that blocks the Windows release.
3. [Installer](11-installer.md)
4. [Tables](06-tables.md), [ZIP files](07-zip-files.md), [Versions](08-versions.md),
   [Names, dates and links](09-names-dates-links.md). None of these has run on Windows.
5. [Storage](02-storage.md), [Export and reports](03-export-and-reports.md), [Recent files](04-recent-files.md),
   [Scheduled scans](05-scheduled-scans.md)
6. [Organiser](12-organiser.md), [Details pane](14-details-pane.md)
7. [Linux](13-linux.md), only on a real Linux desktop

## These need a person

Ask the owner to do these, one at a time, and write down what they report:

- Sleeping and waking the PC, running on battery, changing the clock, and staying away for the idle-time scan.
- Unplugging a drive or a USB stick, pulling the network cable, and cutting the power during a move.
- Listening to Narrator, and judging whether the screen reader reads things correctly.
- A second PC or a virtual machine without Nearfold or without WebView2, and a real Linux desktop.
- Anything that needs administrator rights: full memory dumps and `node scripts/drives.mjs`.

## Not merged yet: test only after the owner has had it merged

| Branch | What it changes | What to test |
|---|---|---|
| `claude/project-thread-y609u8` | Organise leaves files that are already organised where they are | Run Organise twice on copies, by type and by month: the second run says "Already organised" and nests nothing. A folder holding one kind of file stays. Undo works |
| `claude/project-thread-q0xolz` | A Download button for each AI model. Never tried on Windows, and no whole model was downloaded by the app | The list "Downloading a model" in `10-ai.md` on that branch. Rule 4 applies to every download |

Work on the error and waiting screens and on the Linux package was still going on when this was written, so its
changes are not in this list.
