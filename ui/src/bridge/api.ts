// The only file that calls Rust.
import { invoke } from "@tauri-apps/api/core";
import type {
  AppError,
  FileRow,
  Page,
  PrivacyStatus,
  Root,
  ScanError,
  ScanJob,
  SearchQuery,
} from "./types";

export const api = {
  addRoot: () => invoke<Root | null>("add_root"),
  listRoots: () => invoke<Root[]>("list_roots"),
  removeRoot: (rootId: number) => invoke<void>("remove_root", { rootId }),
  startScan: (rootId: number) => invoke<ScanJob>("start_scan", { rootId }),
  pauseScan: (jobId: number) => invoke<ScanJob>("pause_scan", { jobId }),
  resumeScan: (jobId: number) => invoke<ScanJob>("resume_scan", { jobId }),
  cancelScan: (jobId: number) => invoke<ScanJob>("cancel_scan", { jobId }),
  listScanJobs: () => invoke<Page<ScanJob>>("list_scan_jobs"),
  listScanErrors: (jobId: number, cursor?: string) =>
    invoke<Page<ScanError>>("list_scan_errors", { jobId, cursor }),
  searchFiles: (query: SearchQuery) => invoke<Page<FileRow>>("search_files", { query }),
  getPrivacyStatus: () => invoke<PrivacyStatus>("get_privacy_status"),
  resetIndex: () => invoke<void>("reset_index", { confirm: true }),
};

/** Rust sends a plain sentence for the person. Anything else is a fault in the app itself. */
export function errorOf(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return { code: String(error.code), message: String(error.message) };
  }
  return { code: "INTERNAL", message: "Something went wrong in Nearfold. Try again." };
}
