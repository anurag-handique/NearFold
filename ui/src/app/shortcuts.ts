import type { Screen } from "./context";

export const SCREEN_KEYS: Readonly<Record<string, Screen>> = {
  "1": "overview",
  "2": "files",
  "3": "storage",
  "4": "activity",
  "5": "privacy",
  "6": "collections",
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
  ["Go to Storage", "Ctrl+3"],
  ["Go to Activity", "Ctrl+4"],
  ["Go to Privacy", "Ctrl+5"],
  ["Go to Collections", "Ctrl+6"],
  ["Open Settings", "Ctrl+,"],
];
