// The shapes the core sends and accepts. Kept in step with docs/CONTRACTS.md and crates/core/src/types.rs.

export type Page<T> = { items: T[]; nextCursor: string | null };

export type Root = {
  id: number;
  displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;
  files: number;
};

export type ScanJob = {
  id: number;
  rootId: number;
  state: "running" | "paused" | "completed" | "cancelled" | "failed" | "interrupted";
  filesSeen: number;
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
