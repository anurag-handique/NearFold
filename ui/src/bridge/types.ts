// The shapes the core sends and accepts. Kept in step with docs/CONTRACTS.md and crates/core/src/types.rs.

export type Page<T> = { items: T[]; nextCursor: string | null };

export type Root = {
  id: number;
  displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;
  files: number;
};

/** What a file with settings would change. Nothing has changed yet. */
export type ImportPreview = {
  id: number;
  changes: {
    key: string;
    from: string;
    to: string;
    /** It hides or protects less than now, so it needs the person's agreement. */
    weaker: boolean;
  }[];
  /** Skip rules that would be added. */
  rules: { kind: ExclusionKind; pattern: string }[];
};

export type ScanJob = {
  id: number;
  /** "copies" compares the files of every folder, and its `rootId` is 0. "moves" moves approved files. */
  kind: "scan" | "copies" | "moves";
  rootId: number;
  /** One job runs at a time. The others are "queued" and start by themselves. */
  state: "queued" | "running" | "paused" | "completed" | "cancelled" | "failed" | "interrupted";
  filesSeen: number;
  /** How many files there are to compare. Null for a scan, and until it is known. */
  filesTotal: number | null;
  bytesSeen: number;
  /** Everything skipped, links included. */
  errors: number;
  startedMs: number;
  finishedMs: number | null;
  /** Relative to the chosen folder and empty for that folder itself. Null when no scan is running. */
  currentFolder: string | null;
};

export type ScanError = { id: number; path: string; reason: string };

export type ExclusionKind = "path" | "dir_name" | "extension";
export type Exclusion = {
  id: number;
  /** `null` applies to every folder. */
  rootId: number | null;
  kind: ExclusionKind;
  pattern: string;
};

export type Sort = "relevance" | "name" | "size" | "modified";
export type SearchQuery = {
  text: string;
  rootId?: number;
  extensions?: readonly string[];
  minSize?: number;
  maxSize?: number;
  modifiedAfterMs?: number;
  modifiedBeforeMs?: number;
  sort: Sort;
  descending: boolean;
  cursor?: string;
  limit?: number;
};

export type FileRow = {
  id: number;
  name: string;
  displayFolder: string;
  extension: string;
  size: number;
  modifiedMs: number | null;
  /** The drive could not be reached at the last scan. */
  missing: boolean;
  cloudOnly: boolean;
};

export type FileDetails = FileRow & {
  createdMs: number | null;
  /** False for programs and scripts, which can only be shown in their folder. */
  openable: boolean;
  /** Other files known to have the same contents. */
  copies: number;
};

export type DuplicateSummary = {
  checkedMs: number | null;
  /** Files were added or changed since the last check. */
  outdated: boolean;
  groups: number;
  extraBytes: number;
  /** Folders that are not connected, whose files are left out. */
  notConnected: number;
};

export type DuplicateGroup = {
  /** One of the files, which stands for the group. */
  fileId: number;
  name: string;
  extension: string;
  size: number;
  copies: number;
  extraBytes: number;
};

export type CopyRow = {
  id: number;
  name: string;
  displayFolder: string;
  modifiedMs: number | null;
  /** Another name of a file listed before it. */
  sameFile: boolean;
};

/** File sizes added up, not space on the disk. */
export type StorageSummary = {
  files: number;
  bytes: number;
  cloudBytes: number;
  byExtension: { extension: string; files: number; bytes: number }[];
  byFolder: { displayPath: string; loose: boolean; files: number; bytes: number }[];
  byDrive: { name: string; capacity: number | null; connected: boolean; files: number; bytes: number }[];
  byRoot: { rootId: number; bytes: number }[];
};

export type RebuildResult = {
  folders: number;
  foldersKept: boolean;
  rulesKept: boolean;
  settingsKept: boolean;
};

export type PrivacyStatus = {
  indexPath: string;
  indexBytes: number;
  logPath: string;
  encrypted: boolean;
  networkFeatures: string[];
};

/** Holds only the settings the core supports. The interface hides every other one. */
export type Settings = Readonly<Record<string, string>>;

export type ErrorCode =
  | "NOT_FOUND"
  | "NOT_ALLOWED"
  | "PERMISSION_DENIED"
  | "UNAVAILABLE"
  | "ALREADY_RUNNING"
  | "INVALID_INPUT"
  | "NOT_OPENABLE"
  | "INDEX_DAMAGED"
  | "INDEX_TOO_NEW"
  | "INTERNAL";

export type AppError = { code: ErrorCode; message: string };

export type SortBy = "type" | "month";
export type LooseFolder = { id: number; displayPath: string; files: number };
export type PlanItem = {
  number: number;
  name: string;
  /** Inside the folder that is organised. */
  newFolder: string;
  newName: string;
  /** The name is taken there, so the file would get a new one. */
  renamed: boolean;
  /** Why it cannot be moved at all. */
  problem: string | null;
};
/** What would move where. Nothing has happened yet. */
export type MovePlan = { id: number; folder: string; by: SortBy; items: PlanItem[]; more: boolean };
export type Change = {
  id: number;
  by: SortBy;
  folder: string;
  createdMs: number;
  state: "moving" | "undoing" | "ended";
  /** In their new place now, so they can be moved back. */
  moved: number;
  kept: number;
  returned: number;
};
export type ChangeItem = {
  id: number;
  from: string;
  to: string;
  state: "waiting" | "moving" | "moved" | "kept" | "returning" | "returned";
  reason: string | null;
};
