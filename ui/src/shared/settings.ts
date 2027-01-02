import type { Settings } from "../bridge/types";
import { THEMES } from "./theme";

type Choices = readonly (readonly [value: string, label: string])[];
const ON_OFF: Choices = [
  ["on", "On"],
  ["off", "Off"],
];

/** Monday is 0 in `scan.schedule`. */
export const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] as const;

const THEME_CHOICES: Choices = [...THEMES.map(({ id, label }) => [id, label] as const), ["custom", "My own"]];

/** Choices and defaults from docs/SETTINGS.md. */
export const SETTINGS = {
  "general.startScreen": {
    title: "Open to",
    fallback: "overview",
    choices: [
      ["overview", "Overview"],
      ["files", "Files"],
      ["last", "Last screen"],
    ],
  },
  "general.rememberWindow": { title: "Remember window size and position", fallback: "on", choices: ON_OFF },
  "general.doubleClick": {
    title: "Double-click a result",
    fallback: "open",
    choices: [
      ["open", "Open"],
      ["reveal", "Show in folder"],
    ],
  },
  "general.showExtensions": { title: "Show file extensions", fallback: "on", choices: ON_OFF },
  "general.formats": {
    title: "Dates",
    fallback: "system",
    choices: [
      ["system", "Same as the system"],
      ["fixed", "02 Jan 2027"],
      ["dmy", "02/01/2027"],
      ["mdy", "01/02/2027"],
      ["ymd", "2027-01-02"],
    ],
  },
  "general.clock": {
    title: "Clock",
    fallback: "system",
    choices: [
      ["system", "Same as the system"],
      ["24", "19:30"],
      ["12", "7:30 pm"],
    ],
  },
  "general.sizeUnits": {
    title: "Sizes of files",
    fallback: "windows",
    choices: [
      ["windows", "KB and MB, as in Windows"],
      ["decimal", "KB and MB of 1,000, as on drives"],
      ["binary", "KiB and MiB"],
    ],
  },
  "general.clicks": {
    title: "Open a file with",
    fallback: "double",
    choices: [
      ["double", "Double-click"],
      ["single", "One click on its name"],
    ],
  },
  "general.autostart": { title: "Start with Windows", fallback: "off", choices: ON_OFF },
  "general.keepRunning": { title: "Keep running by the clock when the window closes", fallback: "off", choices: ON_OFF },
  "general.openKeys": {
    title: "Open the search from any program",
    fallback: "off",
    choices: [
      ["off", "Off"],
      ["ctrl+alt+space", "Ctrl+Alt+Space"],
      ["ctrl+shift+space", "Ctrl+Shift+Space"],
      ["ctrl+alt+n", "Ctrl+Alt+N"],
      ["alt+shift+f", "Alt+Shift+F"],
    ],
  },
  "general.backup": {
    title: "Copy the settings by itself",
    fallback: "off",
    choices: [
      ["off", "Never"],
      ["day", "Every day"],
      ["week", "Every week"],
    ],
  },
  "general.profiles": { title: "Profiles", fallback: "none", choices: [["none", "None"]] },
  "appearance.theme": {
    title: "Theme",
    fallback: "system",
    choices: [
      ["system", "Match the system"],
      ["times", "By time of day"],
      ...THEME_CHOICES,
    ],
  },
  "appearance.dayTheme": { title: "Theme by day", fallback: "light", choices: THEME_CHOICES },
  "appearance.nightTheme": { title: "Theme by night", fallback: "dark", choices: THEME_CHOICES },
  "appearance.dayHours": { title: "Hours of the day", fallback: "07:00-19:00", choices: [["07:00-19:00", "07:00 to 19:00"]] },
  "appearance.customTheme": { title: "My own theme", fallback: "none", choices: [["none", "Not made yet"]] },
  "appearance.accent": {
    title: "Accent colour",
    fallback: "blue",
    choices: [
      ["blue", "Fold blue"],
      ["pine", "Pine"],
      ["clay", "Clay"],
      ["graphite", "Graphite"],
      ["plum", "Plum"],
      ["berry", "Berry"],
      ["teal", "Teal"],
      ["indigo", "Indigo"],
      ["olive", "Olive"],
      ["amber", "Amber"],
    ],
  },
  "appearance.density": {
    title: "Row spacing",
    fallback: "comfortable",
    choices: [
      ["comfortable", "Comfortable"],
      ["compact", "Compact"],
      ["roomy", "Roomy"],
    ],
  },
  "appearance.textSize": {
    title: "Text size",
    fallback: "100",
    choices: [
      ["80", "80%"],
      ["90", "90%"],
      ["100", "100%"],
      ["110", "110%"],
      ["115", "115%"],
      ["120", "120%"],
      ["130", "130%"],
      ["140", "140%"],
      ["150", "150%"],
      ["160", "160%"],
    ],
  },
  "appearance.font": { title: "Font", fallback: "system", choices: [["system", "The font of the system"]] },
  "appearance.codeFont": { title: "Font for code", fallback: "system", choices: [["system", "Usual"]] },
  "appearance.lineSpacing": {
    title: "Line spacing in documents",
    fallback: "normal",
    choices: [
      ["tight", "Tight"],
      ["normal", "Normal"],
      ["wide", "Wide"],
    ],
  },
  "appearance.corners": {
    title: "Corners",
    fallback: "round",
    choices: [
      ["round", "Rounded"],
      ["square", "Square"],
    ],
  },
  "appearance.iconSize": {
    title: "Icons",
    fallback: "normal",
    choices: [
      ["normal", "Normal"],
      ["large", "Large"],
    ],
  },
  "appearance.scrollBars": {
    title: "Scroll bars",
    fallback: "thin",
    choices: [
      ["thin", "Thin"],
      ["wide", "Wide"],
    ],
  },
  "appearance.chartColours": {
    title: "Chart colours",
    fallback: "usual",
    choices: [
      ["usual", "Usual"],
      ["soft", "Soft"],
      ["clear", "Easier to tell apart"],
    ],
  },
  "appearance.codeColours": {
    title: "Code colours",
    fallback: "theme",
    choices: [
      ["theme", "From the theme"],
      ["vivid", "Vivid"],
      ["calm", "Calm"],
      ["plain", "No colours"],
    ],
  },
  "appearance.railSide": {
    title: "Navigation on the",
    fallback: "left",
    choices: [
      ["left", "Left"],
      ["right", "Right"],
    ],
  },
  "appearance.detailsPlace": {
    title: "Details pane is",
    fallback: "side",
    choices: [
      ["side", "Beside the list"],
      ["bottom", "Below the list"],
    ],
  },
  "appearance.statusBar": { title: "Status bar", fallback: "on", choices: ON_OFF },
  "appearance.railItems": { title: "Screens in the navigation", fallback: "usual", choices: [["usual", "Usual"]] },
  "appearance.toolbar": { title: "Buttons in the title bar", fallback: "usual", choices: [["usual", "Usual"]] },
  "appearance.overviewParts": { title: "Parts of the Overview", fallback: "usual", choices: [["usual", "Usual"]] },
  "appearance.focus": {
    title: "Outline of the selected control",
    fallback: "normal",
    choices: [
      ["normal", "Normal"],
      ["thick", "Thick"],
    ],
  },
  "appearance.bigTargets": { title: "Larger buttons", fallback: "off", choices: ON_OFF },
  "appearance.underlineLinks": { title: "Underline links", fallback: "off", choices: ON_OFF },
  "code.lineNumbers": { title: "Line numbers", fallback: "on", choices: ON_OFF },
  "code.wrap": {
    title: "Wrap long lines",
    fallback: "auto",
    choices: [
      ["auto", "Only very long ones"],
      ["on", "Always"],
      ["off", "Never"],
    ],
  },
  "code.tabWidth": {
    title: "Width of a tab",
    fallback: "4",
    choices: [
      ["2", "2"],
      ["4", "4"],
      ["8", "8"],
    ],
  },
  "appearance.detailsPane": { title: "Details pane", fallback: "on", choices: ON_OFF },
  "appearance.sidebar": {
    title: "Navigation",
    fallback: "names",
    choices: [
      ["names", "Icons and names"],
      ["icons", "Icons only"],
    ],
  },
  "appearance.reduceMotion": {
    title: "Reduce motion",
    fallback: "system",
    choices: [
      ["system", "Same as the system"],
      ["on", "On"],
    ],
  },
  "search.sort": {
    title: "Sort results by",
    fallback: "relevance",
    choices: [
      ["relevance", "Best match"],
      ["name", "Name"],
      ["size", "Size"],
      ["modified", "Date"],
    ],
  },
  "search.instant": {
    title: "Search",
    fallback: "typing",
    choices: [
      ["typing", "While I type"],
      ["enter", "When I press Enter"],
    ],
  },
  "search.matchCase": { title: "Tell capital and small letters apart", fallback: "off", choices: ON_OFF },
  "search.wholeWords": { title: "Find whole words only", fallback: "off", choices: ON_OFF },
  "search.pageSize": {
    title: "Results to load first",
    fallback: "100",
    choices: [
      ["50", "50"],
      ["100", "100"],
      ["200", "200"],
      ["500", "500"],
    ],
  },
  "search.keepFilters": { title: "Keep the filters for the next start", fallback: "off", choices: ON_OFF },
  "search.history": { title: "Remember what I search for", fallback: "off", choices: ON_OFF },
  "files.view": {
    title: "Show files as",
    fallback: "list",
    choices: [
      ["list", "List"],
      ["compact", "Dense list"],
      ["grid", "Pictures"],
    ],
  },
  "files.pictureSize": {
    title: "Size of the pictures",
    fallback: "medium",
    choices: [
      ["small", "Small"],
      ["medium", "Medium"],
      ["large", "Large"],
    ],
  },
  "files.group": {
    title: "Group files by",
    fallback: "none",
    choices: [
      ["none", "Nothing"],
      ["type", "Type"],
      ["date", "Date"],
      ["folder", "Folder"],
    ],
  },
  "files.sortByFolder": { title: "Remember the order for each folder", fallback: "off", choices: ON_OFF },
  "files.tabs": {
    title: "Several searches in tabs",
    fallback: "off",
    choices: [
      ["off", "Off"],
      ["on", "On"],
      ["keep", "On, and open them again next time"],
    ],
  },
  "files.split": { title: "Two lists side by side", fallback: "off", choices: ON_OFF },
  "files.columns": { title: "Columns of the list", fallback: "usual", choices: [["usual", "Usual"]] },
  "files.menu": { title: "Right-click menu of a file", fallback: "usual", choices: [["usual", "Usual"]] },
  "preview.pictures": { title: "Show a small picture of photos and PDFs", fallback: "on", choices: ON_OFF },
  "preview.text": {
    title: "Show the text of a document",
    fallback: "auto",
    choices: [
      ["auto", "By itself"],
      ["ask", "When I press Space"],
    ],
  },
  "preview.textSize": {
    title: "Size of the text",
    fallback: "100",
    choices: [
      ["90", "90%"],
      ["100", "100%"],
      ["115", "115%"],
      ["130", "130%"],
      ["150", "150%"],
    ],
  },
  "preview.most": {
    title: "No preview for files larger than",
    fallback: "any",
    choices: [
      ["any", "No limit"],
      ["1", "1 MB"],
      ["10", "10 MB"],
      ["50", "50 MB"],
    ],
  },
  "search.contents": { title: "Search inside documents", fallback: "on", choices: ON_OFF },
  "search.includeOffline": { title: "Include files from offline drives", fallback: "on", choices: ON_OFF },
  "search.meaning": { title: "Search by meaning", fallback: "off", choices: ON_OFF },
  "assistant.on": { title: "Ask questions about my files", fallback: "off", choices: ON_OFF },
  "assistant.model": {
    title: "Model for answers",
    fallback: "fast",
    choices: [
      ["fast", "Gemma, faster"],
      ["careful", "Qwen, slower and more careful"],
    ],
  },
  "assistant.style": {
    title: "Length of answers",
    fallback: "short",
    choices: [
      ["short", "Short, fastest"],
      ["normal", "Normal"],
      ["detailed", "Detailed"],
    ],
  },
  "assistant.sources": {
    title: "Places to answer from",
    fallback: "5",
    choices: [
      ["2", "2, fastest"],
      ["3", "3"],
      ["5", "5, most complete"],
    ],
  },
  "assistant.unload": {
    title: "Free the model’s memory after",
    fallback: "15",
    choices: [
      ["5", "5 minutes without use"],
      ["15", "15 minutes"],
      ["30", "30 minutes"],
      ["60", "1 hour"],
      ["never", "Only when Neofile closes"],
    ],
  },
  "assistant.history": {
    title: "Keep questions and answers",
    fallback: "off",
    choices: [
      ["off", "Until Neofile closes"],
      ["7", "7 days"],
      ["30", "30 days"],
      ["90", "90 days"],
    ],
  },
  "assistant.preferences": { title: "How answers should sound", fallback: "", choices: [["", "No wishes"]] },
  "assistant.suggestChanges": {
    title: "Suggest names and folders",
    fallback: "never",
    choices: [
      ["never", "Never"],
      ["ask", "Ask first"],
    ],
  },
  "voice.on": { title: "Use voice", fallback: "off", choices: ON_OFF },
  "voice.language": {
    title: "I speak",
    fallback: "en",
    choices: [
      ["en", "English"],
      ["hi", "Hindi"],
    ],
  },
  "voice.microphone": { title: "Microphone", fallback: "system", choices: [["system", "Same as the system"]] },
  "voice.speaker": { title: "Speaker", fallback: "system", choices: [["system", "Same as the system"]] },
  "voice.talkKeys": {
    title: "Hold to talk",
    fallback: "ctrl+space",
    choices: [
      ["ctrl+space", "Ctrl+Space"],
      ["ctrl+shift+space", "Ctrl+Shift+Space"],
      ["f8", "F8"],
      ["f9", "F9"],
    ],
  },
  "voice.read": { title: "Read answers aloud", fallback: "off", choices: ON_OFF },
  "scan.ocr": {
    title: "Read scanned pages",
    fallback: "off",
    choices: [
      ["off", "Off"],
      ["eng", "English"],
      ["eng+hin", "English and Hindi"],
    ],
  },
  "scan.photos": { title: "Read text in photos", fallback: "off", choices: ON_OFF },
  "scan.onOpen": { title: "Check for changes when Neofile opens", fallback: "on", choices: ON_OFF },
  "scan.skipSystem": { title: "Skip system, program and cache folders", fallback: "on", choices: ON_OFF },
  "scan.skipHidden": { title: "Skip hidden files", fallback: "on", choices: ON_OFF },
  "scan.schedule": { title: "Scan by itself", fallback: "off", choices: [["off", "Off"]] },
  "scan.scheduleIdle": {
    title: "Only when I am away for",
    fallback: "off",
    choices: [
      ["off", "Any time"],
      ["5", "5 minutes"],
      ["15", "15 minutes"],
      ["30", "30 minutes"],
      ["60", "1 hour"],
    ],
  },
  "scan.scheduleBattery": { title: "Also on battery", fallback: "off", choices: ON_OFF },
  "performance.mode": {
    title: "Performance mode",
    fallback: "balanced",
    choices: [
      ["eco", "Eco"],
      ["balanced", "Balanced"],
      ["performance", "Performance"],
    ],
  },
  "performance.ecoOnBattery": { title: "Use Eco on battery", fallback: "on", choices: ON_OFF },
  "performance.pauseFullScreen": { title: "Pause when a full-screen app is open", fallback: "on", choices: ON_OFF },
  "performance.quietHours": { title: "Quiet hours", fallback: "off", choices: [["off", "Off"]] },
  "performance.pauseBattery": {
    title: "Pause when the battery is below",
    fallback: "off",
    choices: [
      ["off", "Never"],
      ["10", "10%"],
      ["20", "20%"],
      ["30", "30%"],
      ["50", "50%"],
    ],
  },
  "performance.cores": {
    title: "Processor cores to use at most",
    fallback: "auto",
    choices: [
      ["auto", "Automatic"],
      ["1", "1"],
      ["2", "2"],
      ["4", "4"],
      ["6", "6"],
    ],
  },
  "performance.indexLimit": {
    title: "Tell me when the index is larger than",
    fallback: "off",
    choices: [
      ["off", "Never"],
      ["500", "500 MB"],
      ["1000", "1 GB"],
      ["2000", "2 GB"],
      ["5000", "5 GB"],
    ],
  },
  "performance.memoryLimit": {
    title: "Memory for reading documents",
    fallback: "auto",
    choices: [
      ["auto", "Automatic"],
      ["1024", "1 GB"],
      ["512", "512 MB"],
      ["256", "256 MB"],
    ],
  },
  "notify.scanDone": { title: "A long scan has finished", fallback: "off", choices: ON_OFF },
  "notify.problems": { title: "Something needs attention", fallback: "on", choices: ON_OFF },
  "notify.showNames": { title: "Show folder names in notifications", fallback: "off", choices: ON_OFF },
  "notify.sound": { title: "Play a sound", fallback: "on", choices: ON_OFF },
  "notify.quiet": { title: "No notifications at these hours", fallback: "off", choices: [["off", "Off"]] },
  "privacy.clearOnClose": { title: "Clear recent files and searches when Neofile closes", fallback: "off", choices: ON_OFF },
  "privacy.blurAway": { title: "Blur the window while I use another one", fallback: "off", choices: ON_OFF },
  "privacy.lockWithWindows": { title: "Lock Neofile when Windows locks", fallback: "off", choices: ON_OFF },
  "privacy.redactLogs": { title: "Hide folder names in logs", fallback: "on", choices: ON_OFF },
  "privacy.rememberOpened": { title: "Remember files I open", fallback: "on", choices: ON_OFF },
  "privacy.updateCheck": { title: "Look for a newer version at each start", fallback: "off", choices: ON_OFF },
  "privacy.rememberMoved": { title: "Remember where files were", fallback: "on", choices: ON_OFF },
  "shortcuts.keys": { title: "Shortcuts", fallback: "none", choices: [["none", "The usual keys"]] },
  // Remembered by the app and not shown as settings.
  "general.welcomeDone": { title: "Welcome is done", fallback: "off", choices: ON_OFF },
  "general.askHintDone": { title: "The note about AI on the Overview is closed", fallback: "off", choices: ON_OFF },
  "appearance.railWidth": { title: "Width of the navigation", fallback: "auto", choices: [["auto", "Usual"]] },
  "appearance.detailsWidth": { title: "Width of the details pane", fallback: "auto", choices: [["auto", "Usual"]] },
  "files.columnWidths": { title: "Widths of the columns", fallback: "auto", choices: [["auto", "Usual"]] },
  "files.folderSorts": { title: "Orders of folders", fallback: "none", choices: [["none", "None"]] },
  "files.openTabs": { title: "Open tabs", fallback: "none", choices: [["none", "None"]] },
  "search.lastFilters": { title: "Last filters", fallback: "none", choices: [["none", "None"]] },
  "search.recentList": { title: "Recent searches", fallback: "none", choices: [["none", "None"]] },
  "assistant.savedQuestions": { title: "Saved questions", fallback: "none", choices: [["none", "None"]] },
  "appearance.folderLooks": { title: "Colours and icons of folders", fallback: "none", choices: [["none", "None"]] },
  "general.fileDetails": { title: "The details of a file are unfolded", fallback: "on", choices: ON_OFF },
  "general.lastScreen": { title: "Last screen", fallback: "overview", choices: [] },
} as const satisfies Record<string, { title: string; fallback: string; choices: Choices }>;

export type SettingKey = keyof typeof SETTINGS;

/** Switches, the value with which each keeps something, and what that is. The core forgets it with any other value. */
export const KEPT: readonly (readonly [SettingKey, string, SettingKey])[] = [
  ["search.history", "on", "search.recentList"],
  ["search.keepFilters", "on", "search.lastFilters"],
  ["files.sortByFolder", "on", "files.folderSorts"],
  ["files.tabs", "keep", "files.openTabs"],
];

export function settingValue(settings: Settings, key: SettingKey): string {
  return settings[key] ?? SETTINGS[key].fallback;
}

export function isSupported(settings: Settings, key: SettingKey): boolean {
  return settings[key] !== undefined;
}

/** "hours:6", "day:09:00" or "week:0:09:00" in words. */
function scheduleText(value: string): string {
  const [kind, first = "", ...rest] = value.split(":");
  if (kind === "hours") return first === "1" ? "Every hour" : `Every ${first} hours`;
  if (kind === "day") return `Every day at ${[first, ...rest].join(":")}`;
  return `Every ${WEEKDAYS[Number(first)] ?? "week"} at ${rest.join(":")}`;
}

function profileNames(value: string): string {
  try {
    return Object.keys(JSON.parse(value) as object).join(", ");
  } catch {
    return "None";
  }
}

/** The name and the chosen value of a setting, as the Settings screen shows them. */
export function settingText(key: string, value: string): [title: string, value: string] {
  const setting = Object.entries(SETTINGS).find(([known]) => known === key)?.[1];
  const label = (setting?.choices as Choices | undefined)?.find(([choice]) => choice === value)?.[1];
  if (key === "shortcuts.keys" && !label) return ["Shortcuts", value.replaceAll(" ", ", ").replaceAll(":", " ")];
  if (key === "performance.quietHours" && !label) return ["Quiet hours", value.replace("-", " to ")];
  if (key === "notify.quiet" && !label) return ["No notifications at these hours", value.replace("-", " to ")];
  if (key === "appearance.dayHours" && !label) return ["Hours of the day", value.replace("-", " to ")];
  if (key === "appearance.customTheme" && !label) return ["My own theme", "My colours"];
  if (key === "general.profiles" && !label) return ["Profiles", profileNames(value)];
  if (["appearance.railItems", "appearance.toolbar", "appearance.overviewParts", "files.columns", "files.menu"].includes(key) && !label) return [setting?.title ?? key, "My own order"];
  if (key === "scan.schedule" && !label) return ["Scan by itself", scheduleText(value)];
  return [setting?.title ?? key, label ?? value];
}
