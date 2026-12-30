import { invoke } from "@tauri-apps/api/core";
import type {
  AppError,
  Change,
  ChangeItem,
  CopyRow,
  DuplicateGroup,
  DuplicateSummary,
  Exclusion,
  ExclusionKind,
  FileDetails,
  FileRow,
  ImportPreview,
  LooseFolder,
  MovePlan,
  Page,
  PrivacyStatus,
  RebuildResult,
  Root,
  ScanError,
  ScanJob,
  SearchQuery,
  Settings,
  SortBy,
  StorageSummary,
} from "./types";

/** Everything the interface can ask for. It sends IDs and typed text, never a path to act on. */
export type Core = {
  addRoot(): Promise<Root | null>;
  listRoots(): Promise<Root[]>;
  removeRoot(rootId: number): Promise<void>;
  listExclusions(): Promise<Exclusion[]>;
  addExclusion(rootId: number | null, kind: ExclusionKind, pattern: string): Promise<Exclusion>;
  removeExclusion(exclusionId: number): Promise<void>;
  startScan(rootId: number): Promise<ScanJob>;
  pauseScan(jobId: number): Promise<ScanJob>;
  resumeScan(jobId: number): Promise<ScanJob>;
  cancelScan(jobId: number): Promise<ScanJob>;
  listScanJobs(cursor?: string): Promise<Page<ScanJob>>;
  listScanErrors(jobId: number, cursor?: string): Promise<Page<ScanError>>;
  searchFiles(query: SearchQuery): Promise<Page<FileRow>>;
  getFile(fileId: number): Promise<FileDetails>;
  openFile(fileId: number): Promise<void>;
  revealFile(fileId: number): Promise<void>;
  getSettings(): Promise<Settings>;
  setSetting(key: string, value: string): Promise<Settings>;
  /** Rust opens the system's dialogs, so no path comes here. False or null means cancelled. */
  exportSettings(withRules: boolean): Promise<boolean>;
  chooseImport(): Promise<ImportPreview | null>;
  applyImport(importId: number, allowWeaker: boolean): Promise<Settings>;
  resetSettings(): Promise<Settings>;
  getPrivacyStatus(): Promise<PrivacyStatus>;
  resetIndex(): Promise<void>;
  /** Works only while the index is damaged. */
  rebuildIndex(): Promise<RebuildResult>;
  getStorageSummary(): Promise<StorageSummary>;
  findDuplicates(): Promise<ScanJob>;
  getDuplicateSummary(): Promise<DuplicateSummary>;
  listDuplicateGroups(cursor?: string): Promise<Page<DuplicateGroup>>;
  listCopies(fileId: number, cursor?: string): Promise<Page<CopyRow>>;
  /** The usual extension of what the contents are, when the name says something else. */
  getUnexpectedType(fileId: number): Promise<string | null>;
  /** Null when this version cannot move files; the interface then shows nothing about it. */
  listLooseFolders(): Promise<LooseFolder[] | null>;
  /** Changes nothing. */
  planMoves(folderId: number, by: SortBy): Promise<MovePlan>;
  /** Moves the files with these numbers and no others. */
  approveMoves(planId: number, numbers: number[]): Promise<ScanJob>;
  undoChange(changeId: number): Promise<ScanJob>;
  listChanges(): Promise<Change[]>;
  listChangeItems(changeId: number, cursor?: string): Promise<Page<ChangeItem>>;
};

/** The one place in the interface that calls Tauri. */
export const tauriCore: Core = {
  addRoot: () => invoke("add_root"),
  listRoots: () => invoke("list_roots"),
  removeRoot: (rootId) => invoke("remove_root", { rootId }),
  listExclusions: () => invoke("list_exclusions"),
  addExclusion: (rootId, kind, pattern) => invoke("add_exclusion", { rootId, kind, pattern }),
  removeExclusion: (exclusionId) => invoke("remove_exclusion", { exclusionId }),
  startScan: (rootId) => invoke("start_scan", { rootId }),
  pauseScan: (jobId) => invoke("pause_scan", { jobId }),
  resumeScan: (jobId) => invoke("resume_scan", { jobId }),
  cancelScan: (jobId) => invoke("cancel_scan", { jobId }),
  listScanJobs: (cursor) => invoke("list_scan_jobs", { cursor }),
  listScanErrors: (jobId, cursor) => invoke("list_scan_errors", { jobId, cursor }),
  searchFiles: (query) => invoke("search_files", { query }),
  getFile: (fileId) => invoke("get_file", { fileId }),
  openFile: (fileId) => invoke("open_file", { fileId }),
  revealFile: (fileId) => invoke("reveal_file", { fileId }),
  getSettings: () => invoke("get_settings"),
  setSetting: (key, value) => invoke("set_setting", { key, value }),
  exportSettings: (withRules) => invoke("export_settings", { withRules }),
  chooseImport: () => invoke("choose_import"),
  applyImport: (importId, allowWeaker) => invoke("apply_import", { importId, allowWeaker }),
  resetSettings: () => invoke("reset_settings", { confirm: true }),
  getPrivacyStatus: () => invoke("get_privacy_status"),
  resetIndex: () => invoke("reset_index", { confirm: true }),
  rebuildIndex: () => invoke("rebuild_index", { confirm: true }),
  getStorageSummary: () => invoke("get_storage_summary"),
  findDuplicates: () => invoke("find_duplicates"),
  getDuplicateSummary: () => invoke("get_duplicate_summary"),
  listDuplicateGroups: (cursor) => invoke("list_duplicate_groups", { cursor }),
  listCopies: (fileId, cursor) => invoke("list_copies", { fileId, cursor }),
  getUnexpectedType: (fileId) => invoke("get_unexpected_type", { fileId }),
  listLooseFolders: () => invoke("list_loose_folders"),
  planMoves: (folderId, by) => invoke("plan_moves", { folderId, by }),
  approveMoves: (planId, numbers) => invoke("approve_moves", { planId, numbers }),
  undoChange: (changeId) => invoke("undo_change", { changeId }),
  listChanges: () => invoke("list_changes"),
  listChangeItems: (changeId, cursor) => invoke("list_change_items", { changeId, cursor }),
};

/** Commands fail with an `AppError`. Anything else is a fault in Nearfold and gets a plain sentence. */
export function toAppError(problem: unknown): AppError {
  if (typeof problem === "object" && problem !== null && "code" in problem && "message" in problem) {
    const { code, message } = problem;
    if (typeof code === "string" && typeof message === "string") return problem as AppError;
  }
  return {
    code: "INTERNAL",
    message: "Something went wrong inside Nearfold. Your files are not affected. Try again.",
  };
}
