import type { Settings } from "../bridge/types";
import { SETTINGS, isSupported, settingValue, type SettingKey } from "./settings";

/** The setting when there are no profiles. */
export const NO_PROFILES = "none";
export const MOST_PROFILES = 12;
export const LONGEST_NAME = 40;

/** What a profile holds: how the app looks and behaves, and nothing about privacy or about what is read. */
export const inProfile = (key: SettingKey): boolean =>
  (/^(?:appearance|code|performance|preview)\./.test(key) && !["appearance.railWidth", "appearance.detailsWidth", "appearance.folderLooks"].includes(key)) ||
  ["files.view", "files.pictureSize", "files.columns", "files.group", "search.sort", "notify.scanDone", "notify.problems"].includes(key);

export type Profiles = Readonly<Record<string, Settings>>;

export function readProfiles(value: string): Profiles {
  if (value === NO_PROFILES) return {};
  try {
    return JSON.parse(value) as Profiles;
  } catch {
    return {};
  }
}

export const writeProfiles = (profiles: Profiles): string => (Object.keys(profiles).length === 0 ? NO_PROFILES : JSON.stringify(profiles));

/** Everything a profile holds, as it is now. */
export function takeProfile(settings: Settings): Settings {
  const keys = (Object.keys(SETTINGS) as SettingKey[]).filter((key) => inProfile(key) && isSupported(settings, key));
  return Object.fromEntries(keys.map((key) => [key, settingValue(settings, key)]));
}

/** What differs from now. A setting that a newer version added is not in an older profile and stays as it is. */
export function changesFor(profile: Settings, settings: Settings): (readonly [SettingKey, string])[] {
  return (Object.keys(SETTINGS) as SettingKey[]).flatMap((key) => {
    const value = profile[key];
    return value !== undefined && inProfile(key) && isSupported(settings, key) && settingValue(settings, key) !== value ? [[key, value] as const] : [];
  });
}
