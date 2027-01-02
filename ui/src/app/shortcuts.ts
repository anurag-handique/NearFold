import type { Screen } from "./context";

/** `fixed` ones follow from how lists and dialogs work everywhere, so they cannot be changed. */
type Shortcut = { id: string; label: string; keys: string; fixed?: boolean };

export const SHORTCUTS = [
  { id: "search", label: "Go to search", keys: "ctrl+k" },
  { id: "actions", label: "Quick actions", keys: "ctrl+shift+k" },
  { id: "talk", label: "Talk, while you hold the keys", keys: "ctrl+space", fixed: true },
  { id: "open", label: "Open the selected file", keys: "enter", fixed: true },
  { id: "reveal", label: "Show in folder", keys: "ctrl+enter" },
  { id: "clear", label: "Clear the search or close a panel", keys: "escape", fixed: true },
  { id: "details", label: "Show or hide the details pane", keys: "ctrl+i" },
  { id: "names", label: "Show or hide navigation names", keys: "ctrl+b" },
  { id: "pause", label: "Pause or resume scanning", keys: "ctrl+shift+p" },
  { id: "overview", label: "Go to Overview", keys: "ctrl+1" },
  { id: "files", label: "Go to Files", keys: "ctrl+2" },
  { id: "storage", label: "Go to Storage", keys: "ctrl+3" },
  { id: "activity", label: "Go to Activity", keys: "ctrl+4" },
  { id: "privacy", label: "Go to Privacy", keys: "ctrl+5" },
  { id: "collections", label: "Go to Collections", keys: "ctrl+6" },
  { id: "knowledge", label: "Go to Knowledge", keys: "ctrl+7" },
  { id: "ask", label: "Go to Ask", keys: "ctrl+8" },
  { id: "settings", label: "Open Settings", keys: "ctrl+," },
  { id: "recent", label: "Show recent files", keys: "ctrl+shift+e" },
  { id: "newTab", label: "New tab in Files", keys: "ctrl+t" },
  { id: "closeTab", label: "Close the tab", keys: "ctrl+w" },
  { id: "nextTab", label: "Next tab", keys: "ctrl+tab", fixed: true },
  { id: "scan", label: "Scan all folders now", keys: "ctrl+r" },
  { id: "theme", label: "Switch between light and dark", keys: "ctrl+shift+l" },
  { id: "larger", label: "Larger text", keys: "ctrl+=" },
  { id: "smaller", label: "Smaller text", keys: "ctrl+-" },
  { id: "usualSize", label: "Usual text size", keys: "ctrl+0" },
] as const satisfies readonly Shortcut[];

export type ShortcutId = (typeof SHORTCUTS)[number]["id"];
export type Keys = Readonly<Record<ShortcutId, string>>;

/** The value of the setting when nothing was changed. */
export const USUAL = "none";
/** Text boxes need these. */
const EDITING = ["a", "c", "v", "x", "y", "z"].map((key) => `ctrl+${key}`);

const list: readonly Shortcut[] = SHORTCUTS;
const usualKeys = Object.fromEntries(SHORTCUTS.map(({ id, keys }) => [id, keys])) as Record<ShortcutId, string>;

export function screenFor(id: ShortcutId): Screen | undefined {
  const screens: readonly Screen[] = ["overview", "files", "storage", "activity", "privacy", "collections", "knowledge", "ask", "settings"];
  return screens.find((screen) => screen === id);
}

/** The keys of an event in one form, such as "ctrl+shift+p". Null for a modifier alone and for Alt. */
export function pressed(event: Pick<KeyboardEvent, "key" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">): string | null {
  if (event.altKey || event.metaKey || ["Control", "Shift", "Dead"].includes(event.key)) return null;
  // Plus is on a key of its own, or with Shift on the key with "=", depending on the keyboard.
  if (event.ctrlKey && event.key === "+") return "ctrl+=";
  return [event.ctrlKey && "ctrl", event.shiftKey && "shift", event.key.toLowerCase()].filter(Boolean).join("+");
}

/** Why these keys cannot be used for an action. Null when they can. */
export function refusal(id: ShortcutId, keys: string, current: Keys): string | null {
  const user = list.find((each) => each.id !== id && current[each.id as ShortcutId] === keys);
  if (user) return `${keyNames(keys).join("+")} is already used by “${user.label}”. Choose another.`;
  if (EDITING.includes(keys)) return `${keyNames(keys).join("+")} is needed for editing text. Choose another.`;
  if (!/^ctrl\+(?:shift\+)?(?:\S|enter)$/u.test(keys)) return "Hold Ctrl, or Ctrl and Shift, and press a letter, number or sign.";
  return null;
}

/** Reads the setting. Anything unknown, or that clashes, falls back to the usual keys. */
export function readKeys(value: string): Keys {
  const keys = { ...usualKeys };
  if (value === USUAL) return keys;
  const changes = value.split(" ").flatMap((part) => {
    const at = part.indexOf(":");
    const shortcut = SHORTCUTS.find(({ id }) => id === part.slice(0, at));
    return shortcut && !("fixed" in shortcut) ? [[shortcut.id, part.slice(at + 1)] as const] : [];
  });
  // All at once, because two actions can have swapped their keys.
  const wanted = { ...keys, ...Object.fromEntries(changes) };
  // The person's own keys win over the usual ones of an action that came with a later version. That one has none then.
  const own = new Set<ShortcutId>(changes.map(([id]) => id));
  for (const { id, ...rest } of SHORTCUTS) {
    if (!own.has(id) && !("fixed" in rest) && changes.some(([, taken]) => taken === wanted[id])) wanted[id] = "";
  }
  const clash = changes.some(([id, chosen]) => refusal(id, chosen, wanted) !== null);
  return clash ? keys : wanted;
}

/** The setting for these keys: only what differs from usual. */
export function writeKeys(keys: Keys): string {
  const changed = SHORTCUTS.filter(({ id }) => keys[id] !== usualKeys[id] && keys[id] !== "");
  return changed.map(({ id }) => `${id}:${keys[id]}`).join(" ") || USUAL;
}

/** Keys that people know from other programs. Only what differs from usual. */
export const KEY_SETS = [
  { id: "code", label: "Like VS Code", value: "search:ctrl+p actions:ctrl+shift+p pause:ctrl+shift+u" },
  { id: "intellij", label: "Like IntelliJ", value: "search:ctrl+shift+n actions:ctrl+shift+a" },
  { id: "explorer", label: "Like File Explorer", value: "search:ctrl+f details:ctrl+shift+d" },
] as const;

/** "ctrl+shift+p" as it is printed on the keys: Ctrl, Shift, P. */
export function keyNames(keys: string): string[] {
  const names: Record<string, string> = { ctrl: "Ctrl", shift: "Shift", enter: "Enter", space: "Space", escape: "Esc", tab: "Tab" };
  const parts = /^(ctrl\+)?(shift\+)?(.+)$/u.exec(keys)?.slice(1) ?? [];
  return parts.flatMap((part) => {
    if (!part) return [];
    const key = part.length > 1 ? part.replace(/\+$/, "") : part;
    return [names[key] ?? key.toUpperCase()];
  });
}
