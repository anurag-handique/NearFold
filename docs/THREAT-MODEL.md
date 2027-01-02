# Threat model and privacy data flow

## Assets
File contents, file names and paths, the index, later extracted text and prompts.

## Data flow

| Data | Read from | Stored | Leaves the machine |
|---|---|---|---|
| Names, sizes, dates | Approved folders | SQLite in the per-user app data folder | No |
| Contents, for finding copies | Files in approved folders with the same size as another file, only when the person starts the check | Not stored; only hashes and the type are | No |
| First 8 KiB of contents, for the real file type | The file selected in Files, and files read for copies | Not stored; only the type is | No |
| Text of documents, while "Search inside documents" is on | Documents in approved folders, by type. Files that usually hold passwords or keys are left out by name | The text itself, in the same database, up to 8 MiB for each document | No |
| The text of documents once more, cleaned and cut into pieces for answers | The text in the index | Same database. Made from that text and deleted with it | No |
| Short prints of document text, to find similar documents | The text in the index | Same database: hashes of words in groups of three, at most 1 KiB for each document. Deleted with the text | No |
| Vectors: numbers that stand for the meaning of a passage, while "Search by meaning" is on | The text in the index | Same database. Deleted with the text. Something of the text can be guessed from them | No |
| Questions, requests, summaries and suggestions, while the assistant is on | What the person types, passages from the index, and for some requests names of files and folders | Not stored: only the last one, in memory. Tags and names are kept once the person accepts them. They go through pipes to the locked-down AI process on this PC | No |
| AI model files | The file the person picks | A checked copy in `ai-models` in the app data folder, until it is removed | No |
| Record of moved files (stage 4) | Files the person approved for moving | Old and new paths in `changes.db`, beside the index. "Delete index" deletes it too | No |
| Storage history | Sizes in the index, after each scan that finishes | Number of files and bytes for each approved folder and type, with the folder's path, in `history.db` beside the index. A rebuild keeps it. "Delete history" and "Delete index" delete it | No |
| Files opened from Neofile, while "Remember files I open" is on (it is on at first) | Opening a file from Neofile. What is opened in other programs is not seen | Same database: the file, the last time and a count. Deleted by "Clear", by switching it off, and when the file leaves the index or comes under a skip rule or private folder | No |
| Private folders: their paths | What the person picks | Same database. They only keep files out of Recent files: search still finds them | No |
| Former places, while "Remember where files were" is on (it is on at first) | A scan that finds a file moved, renamed or gone | Same database: the old name and folder, also of files that are gone, for up to 180 days and 50,000 entries. Deleted by switching it off, by removing the folder, and for private folders | No |
| File rules, and which new files they have not looked at yet | Rules the person makes | Same database. A rule holds folders and words the person typed | No |
| Time since the last key press or mouse movement, on Windows, while a schedule waits for the person to be away | Windows gives one number for the whole PC; no keys are read | Not stored | No |
| Exported data and reports | What the person ticks | A file at the place they choose in the system's dialog. Not encrypted, and Neofile does not keep track of it; the dialog says so | No |
| Files in the vault | What the person puts in | Encrypted, in a folder the person chose. Where that folder is: `vault.json` beside the index | Yes, with XChaCha20-Poly1305 |
| The lock of the window, while it is on | The person | `app-lock.json` beside the index: what checks the password and the recovery key (Argon2id), never the two themselves. A lock made before 2027 is the header of the vault until its password is changed | Not needed |
| Profile: name, date of birth if given, and a picture | What the person types and picks | `profile.json` beside the index. A photo is cut to 256 dots a side, and its place and camera details are left out. Not in exported settings or data. Kept when the index is deleted. Name and picture show on the lock screen | No |
| Settings and scan errors | App | Same database | No |
| Questions and answers, only if the person keeps them (off at first) | What the person asked, and answers with pieces of documents | `questions.json` beside the index, for 7, 30 or 90 days. Deleted by switching it off and with the index | No |
| Searches, last filters, open tabs and saved questions, each only if the person wants it (off at first) | What the person typed and chose | Same database. Never exported. Deleted by switching it off, and questions one by one; the first three also at every close, if the person wants that | No |
| Copies of the settings, if the person makes them | The settings, without folders, searches or questions | `settings-backups` beside the index, the last 10. Deleted with the index | No |
| Small pictures of photos and PDF pages | Files of the approved folders, read in a process of its own | Memory only | Not stored |
| Saved searches, tags and collections: their names, and for each file in one or with a bookmark or note its place, size and dates. Notes as they were written | What the person types and chooses | Same database. For a file that is gone, for 90 days, so that its tags and note are there again if it comes back. At once when its folder leaves Neofile | No |
| Logs | App | Per-user log folder; error codes, no contents, paths redacted by default | No |

A hash does not show what a file says, but someone with the index and a copy of a file can tell that you
have it. "Delete index" removes the hashes too.

The index is **not encrypted** in the MVP. Another account on the machine is kept out by operating
system permissions. Malware running as you, or someone at your unlocked session, can read it, and can
read your files directly anyway. Since stage 2 it can also hold the text of documents. Someone who has only the
index file, such as an old backup of it, can then read that text, even after the original was deleted. The Privacy Center must say this plainly and offer "delete index".

## Threats and controls

| Threat | Control |
|---|---|
| Script injection through a hostile file name | React escaping, no raw HTML, strict CSP, no remote content |
| Compromised UI reaching the disk | No fs or shell plugin; commands take database IDs; minimal Tauri capabilities |
| Running an indexed program | Programs, scripts, installers, shortcuts, disk images, documents with macros and names without a type can only be revealed, never opened. A list decides, and Windows is asked too (PATHEXT, its own dangerous types, and types that start an interpreter) |
| Leaving approved folders | Canonicalise roots; never follow symlinks or junctions. Opening takes an ID, then compares the true path of the folder and the file with the index |
| File swapped between scan and action | Re-read metadata before any open or later write. On Windows the file's folder is held in place until the system has been asked. The file itself can still be replaced in that moment, and on Linux the folder too |
| Cloud placeholder download | Skip content reads on recall-on-access files, also when finding copies, and refuse to open a cloud-only file. Showing it in its folder is allowed |
| Hostile documents, pictures, music, videos and ZIP files | Read only in a separate process, which gets one open file and not its name or path. Size, depth, time and memory limits. Nothing is written to disk, except by the extraction the person approves (below). The process runs with the person's own rights: there is **no sandbox yet**, so a document that takes it over could read other files. Text is shown as plain text only. A scanned page is drawn by that process and given to Tesseract, one more program, as a plain grey picture, with its own time and memory limits. A photo is unpacked by that same process, after its size was checked. Sound and video are never decoded |
| A ZIP file that writes outside the chosen folder, or over a file | Extraction is shown as a plan first and goes into a new folder. The worker only unpacks and sends bytes; the app writes them, refuses unsafe names, links and anything already there, follows no link, deletes what is incomplete, and copies the internet mark of the ZIP on Windows. System folders and Neofile's own are refused. Not tried on Windows |
| A CSV file that runs a formula | Cells that start like a formula are written so that a spreadsheet shows them as text |
| Names and dates of people gathered in one place | Found from the text already in the index, kept in memory only. Stored are just the person's own corrections and reminders, deleted with the folder. Dates of birth are left out unless asked for |
| Crafted file with settings | Read only after the person picks it, at most 256 KiB, every key and value checked against the known list, and refused as a whole if one is wrong. It cannot add a folder or remove a skip rule. Changes that protect less are shown apart and need their own yes |
| Names on a locked screen | Notifications hold counts only. A folder's name appears only if the person switches that on; file names never. On Linux the text goes to the desktop through `notify-send`, without a shell |
| Prompt injection | Passages are marked as data for the model. Its answer is plain text and cannot start anything, and is shown only when `answer-check` finds each statement in the passage it names. A document that says something false can still give a false answer, so the sources are always shown |
| Code files | They are read as text and never run. Definitions and comments are found by rules with limits on time and size (`crates/code-map`). For an explanation, `.env` files and the like, installed packages and build results are left out, but a password written into ordinary code could still reach the model, which has no internet |
| A model that proposes changes | It can only choose from a fixed list, and a change is only ever a plan. Requests and folder suggestions get no document text. Names and folders are built or checked in the program (`crates/suggest`, `crates/core/src/assist.rs`), the type of a file cannot change, and the person approves each plan, which can be undone |
| A wrong answer | The check above, or "not enough in your documents". It is not proof: in the test on Linux 2 of 35 shown answers were wrong |
| Crafted model file | Only files whose SHA-256 is on the shipped list are opened. A changed copy is refused |
| AI process taken over or using too much | `neofile-model-host` and `llama-server` run with no internet, can read only the model and their own and system files, have a memory limit, and end with the app. Linux: Landlock and seccomp. Windows: an AppContainer without rights and a job object. Without the lock-down nothing starts. Drives without access rights (FAT, exFAT) on Windows are untested |
| Crash reports with parts of a document or question | Switched off for the reading and AI programs. On the owner's Windows 11 PC, 31 December 2026, the text worker, the PDF reader and a stand-in for Tesseract were crashed while holding made-up text: Windows logged no crash and kept none of the text. **Still open, and it blocks the Windows release:** full memory dumps, the real Tesseract and the AI programs |
| Damaged database | WAL, integrity check at start, and damage found later stops every command. On confirmation a new index is made beside the old one and then takes its place. Folders, rules and settings are checked again before they are kept. Originals are never touched |
| Reading a file to compare it | Read-only and with a fixed amount of memory. The same checks as for opening. A file that changed since the scan, or while it was read, is not called a copy |
| Losing or replacing a file while moving it | Only a rename on the same drive: nothing is read, copied or deleted, and the system refuses to replace a file. Each step is on the disk in the journal before the file moves, so after a stop the file is found on one side or the other. A file that changed since the plan stays |
| A move that ends somewhere else | Every folder on the way is held in place and compared with its true path; links are never followed. On Windows the file is moved through an open handle, so it is the file that was checked. On Linux there is a short gap between check and move |
| Moving without approval | The core takes only numbers from the last plan it made itself. A stopped move does not go on by itself at the next start |
| An export that replaces or lands in the wrong file | Rust opens the system's dialog, and no path comes from the interface. The file is filled beside the chosen one and gets the name only when it is complete. Links, Neofile's own folder and other file endings are refused. A file that appeared after the dialog is not replaced |
| Somebody gets the vault folder, or a backup of it | Without the password or the recovery key they see how many files there are and how large. A weak password can be guessed: 12 letters are asked for, and each guess costs 64 MiB and three passes of Argon2id. Changing the password does not reach older copies of the folder |
| A changed, cut or swapped file in the vault | Every piece is checked before it is used, with the vault, the file and its place in it. An older copy of the whole vault put back in its place is not noticed |
| Losing a file on its way into the vault | The copy is read back and compared before it counts, and once more before the original is deleted. Tests stop the program at every step |
| Traces of a file that went into the vault | It leaves the index, also the unused parts of the database. Other copies cannot be reached: backups, sync services, mail, and parts of the drive not written over yet. The dialog names them, and nothing is called secure deletion |
| Somebody at the unlocked PC | The vault locks after a time without use, and so can the window. The lock screen is not encryption: the index and the files stay readable on the disk, and whoever can delete `app-lock.json` removes the lock. Windows Hello only answers yes or no to Neofile, and accepts anyone who can sign in to this Windows account with it, also with the PIN. Whoever controls the PC while the vault is open can read it. Copies of the password in the window's memory cannot be wiped |
| Supply chain | Lock files, few dependencies, licence and advisory checks in the build |

## Network

Neofile sends nothing. Under a message of the chat, Copy puts its text on the clipboard and Share opens the panel of
Windows, where the person chooses an app that may send it. Both happen only on a click, and carry file names but no
folders.

The app has no update check and no telemetry. Its own code opens a connection for one thing: downloading an AI
model after the person pressed **Download** and agreed (`crates/model-download`, D-19). Nothing else starts it, not
the start of the app, not switching AI on, not a document or a question. The AI programs talk to each other
over a local connection with an access key: a socket file on Linux, `127.0.0.1` inside the AppContainer on Windows. The web component that shows the
window did contact Microsoft by itself on Windows, until it was started with its network use switched off. The
measurements, before and after, are in [NETWORK.md](NETWORK.md). The switches are Chromium's and not promised to
last, so the check has to be repeated for each release and after larger WebView2 updates.

### Downloading a model

| Threat | Control |
|---|---|
| A wrong, changed or harmful file | The SHA-256 is compared with the shipped list before the file is used; a file that does not match is deleted. The runner checks it again each time it opens it |
| Another address, chosen by a document, the interface or a redirect | The addresses are fixed in the program and the interface gives only a model's ID. Redirects are followed only over HTTPS to `huggingface.co` and `hf.co` hosts |
| Something about the person is sent | The request names the model file only. No account, cookie or identifier, and the program name is not sent. The site sees the PC's internet address and the time, as with any download, and which model was asked for |
| A connection is read or changed on the way | HTTPS with the system's TLS and certificates |
| A server that sends too much, too little or nothing | Stopped above the model's size; given up after a minute of silence; the free disk space is looked at first |

### Voice

| Threat | Control |
|---|---|
| Listening without the person knowing | Off by default. The microphone opens only on the Talk button or Ctrl+Space in Neofile's own window. A panel shows it the whole time. It closes on Esc, after 60 seconds, when another window comes to the front and when the app is locked. No wake word |
| Sound that is kept or sent | It stays in memory, goes to our own process over a pipe and is dropped after it became text. It is never written to a file or a log |
| Sound or text that attacks the speech library | The library runs in its own process, without network, without the person's files and with a memory limit. Of the disk it can read only its own programs and the model folder. On Linux this was tried; on Windows it uses the same limits as the reading process |
| A recording made to attack the reader of its sound | It is read in that same process, which gets only the bytes it asks for and never the file. Damaged files were tried (320 of them), and a crash ends only that file |
| A video or another person gives orders | Spoken words are treated like typed ones and never more: they can search and answer, and a change ends in a plan that needs a click. Nothing is approved by voice |
| A changed model or library | The SHA-256 of the model is compared each time before it is opened. The libraries come with the installer, checked when it is built |
| Reading something private aloud | Off by default, and only answers to spoken requests are read |
