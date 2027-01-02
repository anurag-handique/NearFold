import { createContext, useContext, useMemo, useSyncExternalStore } from "react";
import type { AiModel, ChosenModel, FileGroup, FileRow, ImportPreview } from "../bridge/types";
import type { ExtractPlan, GraphPoint } from "../bridge/documents";
import type { VaultItem } from "../bridge/vault";
import type { VoiceModel } from "../bridge/voice";
import type { Formats } from "../shared/format";
import { SETTINGS, isSupported, type SettingKey } from "../shared/settings";
import { keyNames, readKeys, type ShortcutId } from "./shortcuts";
import type { State, Store } from "./store";

export type Screen = "overview" | "files" | "storage" | "organise" | "activity" | "privacy" | "collections" | "knowledge" | "ask" | "settings";
export type SettingsSection = "profile" | "general" | "appearance" | "layout" | "files" | "search" | "ai" | "voice" | "folders" | "performance" | "notifications" | "privacy" | "shortcuts" | "about";
export type StorageView = "types" | "largest" | "duplicates" | "similar" | "versions" | "old" | "map" | "suggestions" | "history";
export type ActivityView = "history" | "changes" | "alerts";
export type DialogName =
  | { name: "actions" }
  | { name: "licences" | "privacyNotice" | "licenceNotice" }
  | { name: "manage"; rootId: number }
  | { name: "remove"; rootId: number }
  | { name: "skipRules" }
  | { name: "grouping"; file: FileRow }
  | { name: "exportSettings" | "settingsText" | "settingsBackups" }
  | { name: "exportData"; activityOnly?: boolean }
  | { name: "exportReport"; group: FileGroup }
  | { name: "importSettings"; preview: ImportPreview; /** Where it comes from, when it is not a file. */ from?: "copy" | "text" }
  | { name: "addModel"; chosen: ChosenModel }
  | { name: "removeModel"; model: AiModel }
  | { name: "downloadModel"; model: AiModel }
  | { name: "downloadVoice" | "removeVoice"; model: VoiceModel }
  | { name: "resetSettings" }
  | { name: "deleteIndex" }
  | { name: "rebuildIndex" }
  | { name: "tables"; file: FileRow }
  | { name: "transcribe"; file: FileRow }
  | { name: "extract"; plan: ExtractPlan }
  | { name: "facts"; file: FileRow }
  | { name: "suggest"; file: FileRow }
  | { name: "summary"; file: FileRow }
  | { name: "vault"; step: VaultStep }
  | { name: "appLock"; step: "set" | "change" | "remove" };

export type VaultStep =
  | { do: "make" | "unlock" | "password" | "recovery" | "forget" }
  | { do: "add"; file: FileRow }
  | { do: "read" | "remove"; item: VaultItem };

/** Pages that a person sees once, or only in some state. The development app can go to each of them. */
export type DevPage = "welcome" | "start" | "profile" | "lock" | "empty" | "folders" | "scanning";

export type AppContext = {
  store: Store;
  go(screen: Screen): void;
  /** With a setting, its line is brought into view. */
  openSettings(section: SettingsSection, setting?: SettingKey): void;
  openStorage(view: StorageView): void;
  openActivity(view: ActivityView): void;
  openRecent(): void;
  /** Shows where files went. With a name, it starts to look for it. */
  openFormer(name?: string): void;
  /** Shows the coming dates in Knowledge. */
  openReminders(): void;
  /** Shows Files with this search. */
  openSearch(search: { text: string; inside: boolean }): void;
  /** Shows Ask and starts on the request. Changes still need the person's approval. Only what was said aloud is answered aloud. */
  openAsk(request: string, aloud: boolean): void;
  /** Shows Ask, where a folder is chosen to summarise. */
  openSummary(): void;
  /** Shows what is connected to something. */
  openGraph(middle: GraphPoint): void;
  showDialog(dialog: DialogName | null): void;
  /** Shows Welcome again. Only in development, never in a build. */
  showPage?: (page: DevPage) => void;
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
  const { value, choices } = useSetting("general.formats");
  return choices.some(([choice]) => choice === value) ? (value as Formats) : "system";
}

/** The keys of every shortcut as they are now, and as they are shown, such as "Ctrl+K". */
export function useKeys() {
  const { value } = useSetting("shortcuts.keys");
  return useMemo(() => {
    const keys = readKeys(value);
    return { keys, show: (id: ShortcutId) => keyNames(keys[id]).join("+") };
  }, [value]);
}
