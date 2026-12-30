// The shapes sent by Rust. Kept in step with crates/core/src/types.rs and docs/CONTRACTS.md.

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
  errors: number;
  startedMs: number;
  finishedMs: number | null;
  currentFolder: string | null;
};

export type ScanError = { id: number; path: string; reason: string };

export type SortKey = "relevance" | "name" | "size" | "modified";

export type SearchQuery = {
  text: string;
  rootId?: number;
  extensions?: string[];
  minSize?: number;
  maxSize?: number;
  modifiedAfterMs?: number;
  sort: SortKey;
  descending: boolean;
  cursor?: string;
};

export type FileRow = {
  id: number;
  name: string;
  displayFolder: string;
  extension: string;
  size: number;
  modifiedMs: number | null;
  missing: boolean;
  cloudOnly: boolean;
};

export type PrivacyStatus = {
  indexPath: string;
  indexBytes: number;
  logPath: string;
  encrypted: boolean;
  networkFeatures: string[];
};

export type AppError = { code: string; message: string };
