# Contract between the interface and the core

Commands marked "Built" exist since stage 1a or 1b; the others are still a proposal. The Rust types in
`crates/core/src/types.rs` are the source. `ui/src/bridge/types.ts` is written by hand to match, so
change both together: a generator would be a dependency for about ten small types. IDs are integers and times are Unix milliseconds in this
contract. The database stores nanoseconds, which are too large to be exact in JavaScript.

## Commands

| Command | Input | Returns | Notes |
|---|---|---|---|
| `add_root` | none | `Root` or `null` | Built. Rust opens the system folder picker. `null` means cancelled. A folder inside, or around, one already listed is refused |
| `list_roots` | none | `Root[]` | Built |
| `remove_root` | `rootId` | nothing | Built. Removes index entries only. Refused during a scan. Confirm in the interface |
| `list_exclusions` | none | `Exclusion[]` | Built |
| `add_exclusion` | `rootId` or `null`, `kind`, `pattern` | `Exclusion` | Built. Returns the new rule. `null` applies everywhere. A rule that is already there is refused. Takes effect at the next scan |
| `remove_exclusion` | `exclusionId` | nothing | Built. The files come back at the next scan |
| `start_scan` | `rootId` | `ScanJob` | Built. Returns at once. One scan runs at a time for all folders and none is queued: `ALREADY_RUNNING` if one is active |
| `pause_scan`, `resume_scan`, `cancel_scan` | `jobId` | `ScanJob` | Built. Safe to call twice |
| `list_scan_jobs` | `cursor?` | `Page<ScanJob>` | Built. Newest first. A running job carries live numbers |
| `list_scan_errors` | `jobId`, `cursor?` | `Page<ScanError>` | Built |
| `search_files` | `SearchQuery` | `Page<FileRow>` | Built. 100 rows a page by default, 500 at most |
| `get_file` | `fileId` | `FileDetails` | Built. From the index; the disk is not touched |
| `open_file` | `fileId` | nothing | Built. Checks the disk again first. `NOT_OPENABLE` for programs, scripts and unclear types; `NOT_ALLOWED` for a cloud-only file or when something else is in its place |
| `reveal_file` | `fileId` | nothing | Built. The same checks, but for every type. Selects the file in Explorer; on Linux it only opens the folder |
| `get_settings`, `set_setting` | known key and value | `Settings` | Keys and choices are listed in [SETTINGS.md](SETTINGS.md). Built. Unknown keys and values are refused |
| `get_privacy_status` | none | `PrivacyStatus` | Built. Storage paths, index size, network features, encryption |
| `reset_index` | `confirm: true` | nothing | Built. Deletes the index, never user files. Stops a running scan first |
| `get_storage_summary` | `rootId?` | `StorageSummary` | Stage 1c |
| `find_duplicates`, `list_duplicate_groups` | `rootId?`; `cursor?` | `ScanJob`; `Page<DuplicateGroup>` | Stage 1c. Runs as a job |

`find_duplicates` returns the job shape used by scans. Schema version 1 has no job type column, so
stage 1c needs a migration for it.

Settings are a map of key to text, and `set_setting` returns the whole map. Switches are `on` or
`off`. The map holds only what works in this version, and the interface hides the rest. Rust itself applies
`general.rememberWindow`, `search.includeOffline`, `scan.skipSystem`, `scan.skipHidden` and
`privacy.redactLogs`; the others are kept for the interface. `general.welcomeDone` and
`general.lastScreen` are remembered and not shown.

## Progress

There are no events. While a scan is active the interface calls `list_scan_jobs` twice a second and
reads the first job. This needs no event permission, and nothing is missed after a reload. A drive
that appears or disappears is noticed at the next scan.

## Main types

```ts
type Page<T> = { items: T[]; nextCursor: string | null };

type Root = {
  id: number; displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;   // the last scan that finished
  files: number;               // files that search can find
};

type ScanJob = {
  id: number; rootId: number;
  state: "running" | "paused" | "completed" | "cancelled" | "failed" | "interrupted";
  filesSeen: number; bytesSeen: number; errors: number;
  startedMs: number; finishedMs: number | null;
  currentFolder: string | null;  // inside the chosen folder, only while active; "" is the folder itself
};

type ScanError = { id: number; path: string; reason: string };

type PrivacyStatus = {
  indexPath: string; indexBytes: number; logPath: string;
  encrypted: boolean; networkFeatures: string[];
};

type SearchQuery = {
  text: string;
  rootId?: number; extensions?: string[];
  minSize?: number; maxSize?: number;
  modifiedAfterMs?: number; modifiedBeforeMs?: number;
  sort: "relevance" | "name" | "size" | "modified"; descending: boolean;
  cursor?: string; limit?: number;
};

type FileRow = {
  id: number; name: string; displayFolder: string; extension: string;
  size: number; modifiedMs: number | null; missing: boolean; cloudOnly: boolean;
};

type FileDetails = FileRow & {
  createdMs: number | null;
  openable: boolean;           // false for programs, scripts and unclear types
};

type Exclusion = {
  id: number; rootId: number | null;
  kind: "path" | "dir_name" | "extension"; pattern: string;
};

type AppError = { code: ErrorCode; message: string };
type ErrorCode =
  | "NOT_FOUND" | "NOT_ALLOWED" | "PERMISSION_DENIED" | "UNAVAILABLE"
  | "ALREADY_RUNNING" | "INVALID_INPUT" | "NOT_OPENABLE" | "INDEX_DAMAGED"
  | "INDEX_TOO_NEW" | "INTERNAL";
```

- `errors` counts everything skipped, links included.
- `reason` is one of `permission_denied`, `not_found`, `in_use`, `unreadable`, `cloud_only` (a folder
  whose list is only in the cloud) and `link_skipped`. A failed scan has `root_unavailable`, or
  `root_replaced` when a different drive or a link is now in the folder's place.
- `missing` means that the folder or its drive could not be reached at the last scan. Files found to
  be deleted are left out of results.
- `INDEX_TOO_NEW` means a newer version of Nearfold made the index. It is not changed.

`message` is plain text for the person. It must not contain file contents or a stack trace.

## Rules

- Every command checks its input in Rust, even when the interface has already checked it.
- No command accepts a file path, a shell command or SQL.
- The core looks up the ID, then checks again that the file is still inside an approved folder.
- A long task returns a job at once and can be cancelled.
- The interface discards results from an older search when a newer one has been sent.

## Worker messages (stage 2 outline)

One JSON message per line over standard input and output. The core sends `extract` with a request ID, a
path it has already approved, a type and limits. The worker replies with `part` messages (text and
source position), then `done` or `failed` with a reason. The core kills and restarts a worker that
exceeds its time or memory limit. DOCS and CORE settle the details before stage 2.
