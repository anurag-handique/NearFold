# Threat model and privacy data flow

## Assets
File contents, file names and paths, the index, later extracted text and prompts.

## Data flow

| Data | Read from | Stored | Leaves the machine |
|---|---|---|---|
| Names, sizes, dates | Approved folders | SQLite in the per-user app data folder | No |
| Contents, for finding copies | Files in approved folders with the same size as another file, only when the person starts the check | Not stored; only hashes and the type are | No |
| First 8 KiB of contents, for the real file type | The file selected in Files, and files read for copies | Not stored; only the type is | No |
| Record of moved files (stage 4) | Files the person approved for moving | Old and new paths in `changes.db`, beside the index. "Delete index" deletes it too | No |
| Settings and scan errors | App | Same database | No |
| Logs | App | Per-user log folder; error codes, no contents, paths redacted by default | No |

A hash does not show what a file says, but someone with the index and a copy of a file can tell that you
have it. "Delete index" removes the hashes too.

The index is **not encrypted** in the MVP. Another account on the machine is kept out by operating
system permissions. Malware running as you, or someone at your unlocked session, can read it, and can
read your files directly anyway. The Privacy Center must say this plainly and offer "delete index".

## Threats and controls

| Threat | Control |
|---|---|
| Script injection through a hostile file name | React escaping, no raw HTML, strict CSP, no remote content |
| Compromised UI reaching the disk | No fs or shell plugin; commands take database IDs; minimal Tauri capabilities |
| Running an indexed program | Programs, scripts, installers, shortcuts, disk images, documents with macros and names without a type can only be revealed, never opened. A list decides, and Windows is asked too (PATHEXT, its own dangerous types, and types that start an interpreter) |
| Leaving approved folders | Canonicalise roots; never follow symlinks or junctions. Opening takes an ID, then compares the true path of the folder and the file with the index |
| File swapped between scan and action | Re-read metadata before any open or later write. On Windows the file's folder is held in place until the system has been asked. The file itself can still be replaced in that moment, and on Linux the folder too |
| Cloud placeholder download | Skip content reads on recall-on-access files, also when finding copies, and refuse to open a cloud-only file. Showing it in its folder is allowed |
| Hostile documents and archives (Phase 2) | Worker process, size, depth, time and memory limits, no extraction to disk |
| Crafted file with settings | Read only after the person picks it, at most 256 KiB, every key and value checked against the known list, and refused as a whole if one is wrong. It cannot add a folder or remove a skip rule. Changes that protect less are shown apart and need their own yes |
| Names on a locked screen | Notifications hold counts only. A folder's name appears only if the person switches that on; file names never. On Linux the text goes to the desktop through `notify-send`, without a shell |
| Prompt injection (Phase 3) | Document text is data; model may only propose allow-listed tools; writes need your confirmation |
| Damaged database | WAL, integrity check at start, and damage found later stops every command. On confirmation a new index is made beside the old one and then takes its place. Folders, rules and settings are checked again before they are kept. Originals are never touched |
| Reading a file to compare it | Read-only and with a fixed amount of memory. The same checks as for opening. A file that changed since the scan, or while it was read, is not called a copy |
| Losing or replacing a file while moving it | Only a rename on the same drive: nothing is read, copied or deleted, and the system refuses to replace a file. Each step is on the disk in the journal before the file moves, so after a stop the file is found on one side or the other. A file that changed since the plan stays |
| A move that ends somewhere else | Every folder on the way is held in place and compared with its true path; links are never followed. On Windows the file is moved through an open handle, so it is the file that was checked. On Linux there is a short gap between check and move |
| Moving without approval | The core takes only numbers from the last plan it made itself. A stopped move does not go on by itself at the next start |
| Supply chain | Lock files, few dependencies, licence and advisory checks in the build |

## Network

The app's own code opens no connections and has no update check or telemetry. The web component that shows the
window did contact Microsoft by itself on Windows, until it was started with its network use switched off. The
measurements, before and after, are in [NETWORK.md](NETWORK.md). The switches are Chromium's and not promised to
last, so the check has to be repeated for each release and after larger WebView2 updates.
