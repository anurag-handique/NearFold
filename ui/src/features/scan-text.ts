import type { Root, ScanJob } from "../bridge/types";
import { formatCount, formatSize, formatWhen, type Formats } from "../shared/format";

export type FolderStatus = { tone: "good" | "warning" | "busy" | "plain"; text: string };

export function folderStatus(root: Root, jobs: readonly ScanJob[], waiting: readonly number[]): FolderStatus {
  // The scan itself knows first: the folder's own status can be a moment behind it.
  const last = jobs.find((job) => job.rootId === root.id);
  if (last?.state === "running") return { tone: "busy", text: "Scanning" };
  if (last?.state === "paused") return { tone: "busy", text: "Paused" };
  if (waiting.includes(root.id)) return { tone: "plain", text: "Waiting" };
  if (root.status === "unavailable") return { tone: "warning", text: "Unavailable" };
  if (last && last.state !== "completed") return { tone: "warning", text: "Scan not finished" };
  return root.lastScanMs === null
    ? { tone: "plain", text: "Not scanned yet" }
    : { tone: "good", text: "Up to date" };
}

export function folderDetail(root: Root, formats: Formats, bytes?: number): string {
  if (root.status === "unavailable") return "Not connected, or can’t be read. Its index is kept.";
  const size = bytes === undefined ? "" : `, ${formatSize(bytes)}`;
  const files = formatCount(root.files, "file") + size;
  if (root.lastScanMs === null) return root.files === 0 ? "No files yet" : `${files} so far`;
  return `${files}. Scanned ${formatWhen(root.lastScanMs, formats)}`;
}

const REASONS: Record<string, [reason: string, advice: string]> = {
  permission_denied: ["Windows denied access", "Check the folder permissions"],
  in_use: ["Open in another program", "Close it, then scan again"],
  link_skipped: ["Links are not followed", "Add the real folder instead"],
  cloud_only: ["Stored only in the cloud", "Left alone so that nothing is downloaded"],
  not_found: ["Gone before it could be read", "Scan again if it should be there"],
  root_unavailable: ["The folder can’t be reached", "Connect its drive, then scan again"],
  root_replaced: ["A different drive or a link is there now", "Check the drive, or remove this folder and add it again"],
  changed: ["Changed since the last scan", "Scan the folder, then check for copies again"],
  same_file: ["Another name of a file already compared", "Nothing: it uses no extra space"],
  unreadable: ["Could not be read", "Check the drive, then scan again"],
};

/** Why something was skipped, and what the person can do. */
export function skipReason(reason: string): [reason: string, advice: string] {
  return REASONS[reason] ?? ["Could not be read", "Scan again to retry"];
}
