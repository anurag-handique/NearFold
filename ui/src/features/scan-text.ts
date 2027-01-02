import type { Root, ScanJob } from "../bridge/types";
import { formatCount, formatSize, formatWhen, type Formats } from "../shared/format";

export type FolderStatus = { tone: "good" | "warning" | "busy" | "plain"; text: string };

/** What a job does, for a sentence, a title and a command. It is followed by the name of its folder, if it has one. */
export const JOB_NAMES: Record<ScanJob["kind"], { doing: string; paused: string; short: string }> = {
  scan: { doing: "Scanning", paused: "Scan paused", short: "scanning" },
  copies: { doing: "Finding exact copies", paused: "Finding copies is paused", short: "finding copies" },
  texts: { doing: "Reading documents", paused: "Reading documents is paused", short: "reading documents" },
  meaning: {
    doing: "Preparing search by meaning",
    paused: "Preparing search by meaning is paused",
    short: "preparing search by meaning",
  },
  moves: { doing: "Moving files in", paused: "Moving files is paused", short: "moving files" },
};

/** Why a paused job waits, when the person did not pause it. */
const HELD = {
  quietHours: "Waiting until the quiet hours are over",
  lowBattery: "Waiting until the battery is fuller or charging",
  fullScreen: "Waiting while a full-screen app is open",
};
export const heldText = (job: ScanJob) => job.held && HELD[job.held];

export function folderStatus(root: Root, jobs: readonly ScanJob[]): FolderStatus {
  // The scan itself knows first: the folder's own status can be a moment behind it.
  const last = jobs.find((job) => job.rootId === root.id && job.kind === "scan");
  if (last?.state === "running") return { tone: "busy", text: "Scanning" };
  if (last?.state === "paused") return { tone: "busy", text: "Paused" };
  // A drive that is away says so, also while a scan of it waits its turn.
  if (root.status === "unavailable") return { tone: "warning", text: "Unavailable" };
  if (last?.state === "queued") return { tone: "plain", text: "Waiting" };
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
  permission_denied: ["Access was denied", "Check the folder permissions"],
  in_use: ["Open in another program", "Close it, then scan again"],
  link_skipped: ["Links are not followed", "Add the real folder instead"],
  cloud_only: ["Stored only in the cloud", "Left alone so that nothing is downloaded"],
  not_found: ["Gone before it could be read", "Scan again if it should be there"],
  root_unavailable: ["The folder can’t be reached", "Connect its drive, then scan again"],
  root_replaced: ["A different drive or a link is there now", "Check the drive, or remove this folder and add it again"],
  changed: ["Changed since the last scan", "Scan the folder, then check for copies again"],
  same_file: ["Another name of a file already compared", "Nothing: it uses no extra space"],
  password_protected: ["Protected with a password", "Its name can still be found. Neofile never asks for the password"],
  damaged: ["Damaged, or not a complete document", "Open it to see whether it still works"],
  wrong_type: ["Its contents do not fit its name", "Check where the file came from"],
  not_text: ["Has no readable text", "Its name can still be found"],
  unsupported: ["A kind of document that can’t be read yet", "Its name can still be found"],
  too_large: ["Too large to read safely", "Its name can still be found"],
  too_many_entries: ["Too many parts to read safely", "Its name can still be found"],
  suspicious_compression: ["Built in a way that could overload the PC", "Check where the file came from"],
  hostile: ["Built in a way that could harm the PC", "Check where the file came from"],
  crashed: ["The reader stopped at this file", "Its name can still be found"],
  timed_out: ["Took too long to read", "Its name can still be found"],
  internal: ["The reader stopped at this file", "Its name can still be found"],
  unreadable: ["Could not be read", "Check the drive, then scan again"],
};

/** Why something was skipped, and what the person can do. */
export function skipReason(reason: string): [reason: string, advice: string] {
  return REASONS[reason] ?? ["Could not be read", "Scan again to retry"];
}
