import type { SortBy } from "../../bridge/types";

export const SORTED: Record<SortBy, string> = { type: "Sorted by type", month: "Sorted by month", rules: "Moved as your rules suggested", suggested: "Changed as suggested" };

const REASONS: Record<string, string> = {
  name_taken: "A file with this name is already there",
  changed: "Changed after the plan was made",
  not_found: "No longer there",
  in_use: "Open in another program",
  permission_denied: "Access was denied",
  cloud_only: "Stored only in the cloud",
  link_skipped: "A link is in the way, and links are not followed",
  no_folder: "A file is where the folder should be",
  disk_full: "The drive is full",
  other_drive: "On another drive",
  stopped: "Stopped before its turn",
  program: "Programs are left alone unless the rule names their type",
  no_date: "Has no date for the new name or folder",
  keeps_place: "Files of this type keep their name and place",
  bad_name: "The new name would not be allowed",
};

/** Why a file was not moved, or not moved back. */
export function moveReason(reason: string): string {
  return REASONS[reason] ?? "Could not be moved";
}

/** Writes a path from the core with the separator that the folder's own path uses. */
export function inStyle(path: string, folder: string): string {
  return folder.includes("/") ? path : path.replaceAll("/", "\\");
}
