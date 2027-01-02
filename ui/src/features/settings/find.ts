import type { SettingsSection } from "../../app/context";
import type { Settings } from "../../bridge/types";
import { SETTINGS, isSupported, settingValue, type SettingKey } from "../../shared/settings";

/** Remembered by the app, or shown elsewhere than as a line in Settings. */
const NOT_LISTED = new Set<SettingKey>([
  "general.welcomeDone", "general.askHintDone", "general.fileDetails", "general.lastScreen", "appearance.railWidth", "appearance.detailsWidth", "assistant.on", "assistant.model",
  "files.columnWidths", "files.folderSorts", "files.openTabs", "search.lastFilters", "search.recentList", "assistant.savedQuestions",
]);
const IN_LAYOUT = new Set<SettingKey>([
  "appearance.sidebar", "appearance.railSide", "appearance.detailsPane", "appearance.detailsPlace", "appearance.statusBar", "appearance.railItems", "appearance.toolbar", "appearance.overviewParts",
]);
const SECTIONS: Record<string, SettingsSection> = {
  general: "general", appearance: "appearance", code: "appearance", files: "files", preview: "files", search: "search", assistant: "ai", voice: "voice", scan: "folders", performance: "performance", notify: "notifications", privacy: "privacy", shortcuts: "shortcuts",
};
/** Other words that people look for. */
const ALSO: Partial<Record<SettingKey, string>> = {
  "appearance.theme": "dark light mode night colour color scheme",
  "appearance.accent": "color colour highlight",
  "appearance.textSize": "zoom font bigger smaller scale",
  "general.profiles": "profile sets",
  "appearance.density": "row height compact",
  "appearance.font": "typeface",
  "appearance.codeFont": "typeface mono",
  "appearance.railSide": "sidebar menu",
  "appearance.sidebar": "sidebar menu",
  "appearance.railItems": "sidebar menu hide screens",
  "appearance.toolbar": "toolbar hide",
  "appearance.reduceMotion": "animation",
  "appearance.focus": "accessibility",
  "appearance.bigTargets": "accessibility touch",
  "appearance.underlineLinks": "accessibility",
  "files.view": "grid thumbnails icons compact",
  "files.pictureSize": "grid thumbnails",
  "files.columns": "table",
  "files.menu": "context menu",
  "files.split": "split view two panes",
  "search.matchCase": "case sensitive",
  "search.history": "recent searches",
  "search.pageSize": "number of results",
  "preview.pictures": "thumbnails images",
  "general.backup": "backup restore",
  "privacy.blurAway": "hide",
  "performance.cores": "cpu threads",
  "performance.mode": "battery speed eco cpu",
  "performance.quietHours": "pause night",
  "privacy.updateCheck": "update version",
  "scan.ocr": "ocr pictures",
};

export function sectionOf(key: SettingKey): SettingsSection {
  if (key === "privacy.updateCheck") return "about";
  if (key === "search.meaning") return "ai";
  if (key === "general.backup") return "privacy";
  if (key === "privacy.lockWithWindows") return "profile";
  if (key === "scan.ocr" || key === "scan.photos") return "search";
  if (IN_LAYOUT.has(key)) return "layout";
  return SECTIONS[key.split(".")[0] ?? ""] ?? "general";
}

/** Settings whose name, choices or other words hold every word of the text. */
export function findSettings(text: string, supported: (key: SettingKey) => boolean): SettingKey[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const keys = (Object.keys(SETTINGS) as SettingKey[]).filter((key) => !NOT_LISTED.has(key) && supported(key));
  const inTitle = (key: SettingKey) => words.every((word) => SETTINGS[key].title.toLowerCase().includes(word));
  return keys
    .filter((key) => {
      const { title, choices } = SETTINGS[key];
      const all = [title, ...choices.map(([, label]) => label), ALSO[key] ?? "", sectionOf(key)].join(" ").toLowerCase();
      return words.every((word) => all.includes(word));
    })
    .toSorted((a, b) => Number(inTitle(b)) - Number(inTitle(a)));
}

/** What differs from how it was at first. Profiles are things the person made, not a choice, so they stay. */
export function changedIn(section: SettingsSection, settings: Settings): SettingKey[] {
  const keys = Object.keys(SETTINGS) as SettingKey[];
  return keys.filter(
    (key) => !NOT_LISTED.has(key) && key !== "general.profiles" && sectionOf(key) === section && isSupported(settings, key) && settingValue(settings, key) !== SETTINGS[key].fallback,
  );
}

/** How the app looks and behaves: a click in Quick actions may change it. Everything else is only led to. */
export const isHarmless = (key: SettingKey): boolean => /^(?:appearance|code|files|preview|general)\./.test(key) && !NOT_LISTED.has(key) && SETTINGS[key].choices.length > 1;
