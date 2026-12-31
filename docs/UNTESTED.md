# What is not tested yet

Status, 31 December 2026. This lists what is in `main` but nobody has tried by hand on an ordinary Windows PC, or
where a known test is missing. Automated tests are not enough to take a line off.

When you try something, tick it and add the date and the PC. If it fails, leave it open and write what happened. Each
merge into `main` adds its own lines here. What a feature must do is in [FEATURES.md](FEATURES.md).

## Merged on 31 December 2026 without a trial build

The owner chose to merge two branches without trying a Windows build, and to test the parts one by one later. GitHub's
checks were skipped for both.

- First: storage insights, export, reports, scheduled scans and recent files. Linux checks and Windows tests were reported
  as passed on the branch.
- Second: tables, ZIP files, versions, and names and dates. Linux checks were reported as passed. **No test of these ran
  on Windows**, and none on real documents.

**Try first**

- [ ] Opening an index from the version before. It goes from version 9 to 13, and older builds cannot open it
  afterwards. Copy `%LOCALAPPDATA%\io.github.anurag-handique.nearfold` first. Files, tags and notes must still be there.
- [ ] The parts that worked before: a scan, search, the details pane and the organiser.

**Storage**

- [ ] Space map (STO-05): the map and the table, with the mouse and with the keyboard only.
- [ ] Storage history (STO-06): a new measurement after a scan, and "Delete history".
- [ ] Suggestions (STO-07): each has a reason, nothing can be deleted there, and downloads lead to the organiser.

**Export and reports**

- [ ] Export of data (PRV-06): choose a place in the Windows dialog, open the ZIP file, and check that it holds only the
  parts that were ticked.
- [ ] Report of a tag or a collection (KNW-08): open the Word file in Microsoft Word, and the Markdown file.

**Recent files and private folders (SRC-08)**

- [ ] A file opened from Nearfold appears in Recent. "Clear" empties the list, and so does switching it off.
- [ ] A private folder stays out of Recent, and search still finds what is in it.

**Scheduled scans (IDX-13)**

- [ ] A scan starts by itself at the set time while Nearfold is open, and can be paused.
- [ ] "Only when I am away for" waits, and the scan stops when the person returns. This works on Windows only.
- [ ] Real sleep and waking, a change of the clock, and running on battery.

**Tables (DOC-08)**

- [ ] The tables of a real Word, Excel and CSV file are shown correctly. Tables in PDFs are not covered.
- [ ] A table saved as CSV opens correctly in Excel, with Hindi and other special letters.

**ZIP files (ARC-02, ARC-03)**

- [ ] Search finds words in documents inside a real ZIP file. PDFs inside a ZIP are not covered.
- [ ] A skip rule also holds inside ZIP files after the next scan.
- [ ] Extracting shows a plan first, then fills a new folder. No existing file is replaced or changed.
- [ ] A ZIP with a password, a damaged one, a very large one, and one with names Windows does not allow.

**Versions (DUP-04)**

- [ ] Storage, Versions: the groups make sense for real documents, and none is called the right one only for its date.
- [ ] A file that was kept out of a group stays out after another scan.

**Names, dates and links (DOC-09, KNW-04, KNW-06, KNW-07, ADV-03)**

- [ ] "Names and dates" for a real document: each one is right and shows its line.
- [ ] Knowledge: people and organisations, and the related files of a file, each with its evidence.
- [ ] Timeline: a wrong date can be corrected, and stays corrected after another scan.
- [ ] Reminders: one appears in the app at the right time. There is no Windows notification.
- [ ] Health checks on real documents. The list is not saved.
- [ ] Documents in Hindi, and the speed with many documents.

## Already in `main` before that

**AI on Windows**

- [ ] Adding a real model file, search by meaning, and questions with sources (AI-01, SRC-07, AI-03). Only tried with
  real models on Linux. On Windows only a made-up tiny model ran.
- [ ] The memory limit of `llama-server` with a real model, and a model on a USB stick (FAT or exFAT).
- [ ] The official 8-bit file of the search model. Only the 16-bit one was tried.
- [ ] **Blocks the Windows release:** no crash report is kept by the AI programs or the real Tesseract, and none with full
  memory dumps.

**Installer**

- [ ] Installing the present version on a PC without Nearfold, updating over an older version, and removing it.
- [ ] A PC without WebView2. The steps for all of this are in [RELEASE.md](RELEASE.md).

**Organiser**

- [ ] A drive that is unplugged during a move, a network drive, and a PC that loses power.

**Linux**

- [ ] A real desktop, other distributions, a normal AppImage start, upgrades, and a scan from the packages.

## Built but not connected to the app

Nobody can try these in the app yet: `code-map`, `suggest`, `rules` and `watch`, the graph of
connections (KNW-05), and in `assistant` the summaries and the list of actions. Add lines above when one is connected.

## Tried by hand

- 31 December 2026, the owner's Windows PC, with a build from before the organiser and AI: a file that is only online in
  OneDrive was not downloaded, and Narrator read the app correctly. Narrator has not been tried on the newer screens.
