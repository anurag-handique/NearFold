import { createContext, useContext, useSyncExternalStore } from "react";
import type { FileRow, ImportPreview } from "../bridge/types";
import type { Formats } from "../shared/format";
import { SETTINGS, isSupported, type SettingKey } from "../shared/settings";
import type { State, Store } from "./store";

export type Screen = "overview" | "files" | "storage" | "activity" | "privacy" | "collections" | "settings";
export type SettingsSection = "general" | "appearance" | "search" | "folders" | "performance" | "notifications" | "privacy" | "shortcuts";
export type StorageView = "types" | "largest" | "duplicates" | "similar" | "old";
export type DialogName =
  | { name: "actions" }
  | { name: "manage"; rootId: number }
  | { name: "remove"; rootId: number }
  | { name: "skipRules" }
  | { name: "grouping"; file: FileRow }
  | { name: "exportSettings" }
  | { name: "importSettings"; preview: ImportPreview }
  | { name: "resetSettings" }
  | { name: "deleteIndex" }
  | { name: "rebuildIndex" };

export type AppContext = {
  store: Store;
  go(screen: Screen): void;
  openSettings(section: SettingsSection): void;
  openStorage(view: StorageView): void;
  showDialog(dialog: DialogName | null): void;
};

export const AppContextValue = createContext<AppContext | null>(null);

export function useApp(): AppContext {
  const app = useContext(AppContextValue);
  if (!app) throw new Error("The app context is missing");
  return app;
}

export function useStoreState(store: Store): State {
  return useSyncExternalStore(store.subscribe, store.getState);
}

export function useAppState(): State {
  return useStoreState(useApp().store);
}

/** The value of a setting, whether the core supports it, and a way to change it. */
export function useSetting(key: SettingKey) {
  const { store } = useApp();
  const { settings } = useAppState();
  return {
    value: store.settingValue(key),
    supported: isSupported(settings, key),
    choices: SETTINGS[key].choices as readonly (readonly [string, string])[],
    set: (value: string) => void store.setSetting(key, value),
  };
}

export function useFormats(): Formats {
  return useSetting("general.formats").value === "fixed" ? "fixed" : "system";
}
