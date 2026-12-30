import type { Settings } from "../bridge/types";

type Choices = readonly (readonly [value: string, label: string])[];
const ON_OFF: Choices = [
  ["on", "On"],
  ["off", "Off"],
];

/** Choices and defaults from docs/SETTINGS.md. */
export const SETTINGS = {
  "general.startScreen": {
    fallback: "overview",
    choices: [
      ["overview", "Overview"],
      ["files", "Files"],
      ["last", "Last screen"],
    ],
  },
  "general.rememberWindow": { fallback: "on", choices: ON_OFF },
  "general.doubleClick": {
    fallback: "open",
    choices: [
      ["open", "Open"],
      ["reveal", "Show in folder"],
    ],
  },
  "general.showExtensions": { fallback: "on", choices: ON_OFF },
  "general.formats": {
    fallback: "system",
    choices: [
      ["system", "Same as Windows"],
      ["fixed", "Fixed formats"],
    ],
  },
  "appearance.theme": {
    fallback: "system",
    choices: [
      ["system", "Match Windows"],
      ["light", "Light"],
      ["dark", "Dark"],
    ],
  },
  "appearance.accent": {
    fallback: "blue",
    choices: [
      ["blue", "Fold blue"],
      ["pine", "Pine"],
      ["clay", "Clay"],
      ["graphite", "Graphite"],
    ],
  },
  "appearance.density": {
    fallback: "comfortable",
    choices: [
      ["comfortable", "Comfortable"],
      ["compact", "Compact"],
    ],
  },
  "appearance.textSize": {
    fallback: "100",
    choices: [
      ["100", "100%"],
      ["115", "115%"],
      ["130", "130%"],
      ["150", "150%"],
    ],
  },
  "appearance.detailsPane": { fallback: "on", choices: ON_OFF },
  "appearance.sidebar": {
    fallback: "names",
    choices: [
      ["names", "Icons and names"],
      ["icons", "Icons only"],
    ],
  },
  "appearance.reduceMotion": {
    fallback: "system",
    choices: [
      ["system", "Same as Windows"],
      ["on", "On"],
    ],
  },
  "search.sort": {
    fallback: "relevance",
    choices: [
      ["relevance", "Best match"],
      ["name", "Name"],
      ["size", "Size"],
      ["modified", "Date"],
    ],
  },
  "search.includeOffline": { fallback: "on", choices: ON_OFF },
  "scan.onOpen": { fallback: "on", choices: ON_OFF },
  "scan.skipSystem": { fallback: "on", choices: ON_OFF },
  "scan.skipHidden": { fallback: "on", choices: ON_OFF },
  "performance.mode": {
    fallback: "balanced",
    choices: [
      ["eco", "Eco"],
      ["balanced", "Balanced"],
      ["performance", "Performance"],
    ],
  },
  "privacy.redactLogs": { fallback: "on", choices: ON_OFF },
  // Remembered by the app and not shown as settings.
  "general.welcomeDone": { fallback: "off", choices: ON_OFF },
  "general.lastScreen": { fallback: "overview", choices: [] },
} as const satisfies Record<string, { fallback: string; choices: Choices }>;

export type SettingKey = keyof typeof SETTINGS;

export function settingValue(settings: Settings, key: SettingKey): string {
  return settings[key] ?? SETTINGS[key].fallback;
}

export function isSupported(settings: Settings, key: SettingKey): boolean {
  return settings[key] !== undefined;
}
