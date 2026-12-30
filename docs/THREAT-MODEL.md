# Threat model and privacy data flow

## Assets
File contents, file names and paths, the index, later extracted text and prompts.

## Data flow

| Data | Read from | Stored | Leaves the machine |
|---|---|---|---|
| Names, sizes, dates | Approved folders | SQLite in the per-user app data folder | No |
| Hashes | Candidate duplicates only | Same database | No |
| Settings and scan errors | App | Same database | No |
| Logs | App | Per-user log folder; error codes, no contents, paths redacted by default | No |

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
| Cloud placeholder download | Skip content reads on recall-on-access files, and refuse to open a cloud-only file. Showing it in its folder is allowed |
| Hostile documents and archives (Phase 2) | Worker process, size, depth, time and memory limits, no extraction to disk |
| Prompt injection (Phase 3) | Document text is data; model may only propose allow-listed tools; writes need your confirmation |
| Damaged database | WAL, integrity check at start, then the person can delete the index and scan again; originals never touched. Automatic rebuild is stage 1c |
| Supply chain | Lock files, few dependencies, licence and advisory checks in the build |

## Network

The app's own code opens no connections and has no update check or telemetry. This is **not yet
verified for the whole application**: the WebView2 runtime is a Microsoft component with its own
update and service behaviour. Before the Privacy Center claims anything, capture traffic during a
scan and search, and disable what can be disabled.
