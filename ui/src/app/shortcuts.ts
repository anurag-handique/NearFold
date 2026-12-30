import type { Screen } from "./context";

/** The numbers follow the full design. 3 is kept for Storage, which arrives in stage 1c. */
export const SCREEN_KEYS: Readonly<Record<string, Screen>> = {
  "1": "overview",
  "2": "files",
  "4": "activity",
  "5": "privacy",
};

export const SHORTCUTS: readonly (readonly [action: string, keys: string])[] = [
  ["Go to search", "Ctrl+K"],
  ["Quick actions", "Ctrl+Shift+K"],
  ["Open the selected file", "Enter"],
  ["Show in folder", "Ctrl+Enter"],
  ["Clear the search or close a panel", "Esc"],
  ["Show or hide the details pane", "Ctrl+I"],
  ["Show or hide navigation names", "Ctrl+B"],
  ["Pause or resume scanning", "Ctrl+Shift+P"],
  ["Go to Overview", "Ctrl+1"],
  ["Go to Files", "Ctrl+2"],
  ["Go to Activity", "Ctrl+4"],
  ["Go to Privacy", "Ctrl+5"],
  ["Open Settings", "Ctrl+,"],
];
