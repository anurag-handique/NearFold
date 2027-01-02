import { useLayoutEffect, useSyncExternalStore } from "react";
import { ACCENTS, accentTokens, chooseTheme, customTokens, isHex, readCustom, THEMES, USUAL_CUSTOM, type Base, type Chosen } from "../shared/theme";
import { isFontName } from "../shared/fonts";
import { SETTINGS, type SettingKey } from "../shared/settings";
import { useApp, useAppState, useSetting } from "./context";

export function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (changed) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", changed);
      return () => media.removeEventListener("change", changed);
    },
    () => window.matchMedia(query).matches,
  );
}

const minute = () => Math.floor(Date.now() / 60_000);
const never = () => () => {};
function everyMinute(changed: () => void) {
  const timer = setInterval(changed, 15_000);
  return () => clearInterval(timer);
}

/** The time to the minute. It is only looked at again while `on`. */
function useClock(on: boolean): Date {
  return new Date(useSyncExternalStore(on ? everyMinute : never, minute) * 60_000);
}

/** The theme in use, after the system or the clock has been asked. */
export function useChosenTheme(): Chosen {
  const theme = useSetting("appearance.theme").value;
  const settings = {
    theme,
    day: useSetting("appearance.dayTheme").value,
    night: useSetting("appearance.nightTheme").value,
    hours: useSetting("appearance.dayHours").value,
    custom: useSetting("appearance.customTheme").value,
  };
  const dark = useMedia("(prefers-color-scheme: dark)");
  return chooseTheme(settings, dark, useClock(theme === "times"));
}

export function useTheme(): Base {
  return useChosenTheme().base;
}

/** The person's theme if it is as light or dark as asked, and the usual one otherwise. */
function themeFor(base: Base, id: string, custom: string): string {
  const own = id === "custom" ? readCustom(custom)?.base : THEMES.find((each) => each.id === id)?.base;
  return own === base ? id : base;
}

/** Changes between the person's theme by day and the one by night. */
export function useSwitchTheme(): { dark: boolean; label: string; change(): void } {
  const dark = useTheme() === "dark";
  const { set } = useSetting("appearance.theme");
  const custom = useSetting("appearance.customTheme").value;
  const day = themeFor("light", useSetting("appearance.dayTheme").value, custom);
  const night = themeFor("dark", useSetting("appearance.nightTheme").value, custom);
  return { dark, label: dark ? "Switch to light theme" : "Switch to dark theme", change: () => set(dark ? day : night) };
}

const SIZES = SETTINGS["appearance.textSize"].choices.map(([value]) => Number(value));

/** One step larger or smaller. At either end it stays. */
export function nextSize(now: string, step: 1 | -1): string {
  return String(SIZES[Math.min(SIZES.length - 1, Math.max(0, SIZES.indexOf(Number(now) as never) + step))] ?? 100);
}

export function useTextScale(): number {
  return Number(useSetting("appearance.textSize").value) / 100;
}

/** Below this width the details pane opens over the table. Larger text needs a wider window. */
export function useNarrow(): boolean {
  return useMedia(`(width < ${1100 * useTextScale()}px)`);
}

const clear = (style: CSSStyleDeclaration, names: readonly string[]) => names.forEach((name) => style.removeProperty(name));
const OWN = Object.keys(customTokens(USUAL_CUSTOM.light, "#2b5f8f"));

/** Settings that only change a style: their value is put on the page under this name. */
const LOOKS = {
  density: "appearance.density",
  reduceMotion: "appearance.reduceMotion",
  lineSpacing: "appearance.lineSpacing",
  corners: "appearance.corners",
  iconSize: "appearance.iconSize",
  scrollBars: "appearance.scrollBars",
  chartColours: "appearance.chartColours",
  codeColours: "appearance.codeColours",
  railSide: "appearance.railSide",
  detailsPlace: "appearance.detailsPlace",
  statusBar: "appearance.statusBar",
  focus: "appearance.focus",
  bigTargets: "appearance.bigTargets",
  underlineLinks: "appearance.underlineLinks",
  lineNumbers: "code.lineNumbers",
} as const satisfies Record<string, SettingKey>;

function useLooks() {
  const { store } = useApp();
  // The state brings a change here; the store has the value that is in use.
  useAppState();
  const chosen = Object.entries(LOOKS)
    .map(([name, key]) => `${name}=${store.settingValue(key)}`)
    .join(" ");
  useLayoutEffect(() => {
    Object.assign(document.documentElement.dataset, Object.fromEntries(chosen.split(" ").map((each) => each.split("="))));
  }, [chosen]);
}

/** Puts the appearance settings on the page, where tokens.css, themes.css and app.css read them. */
export function useAppearance(): void {
  const { base, palette } = useChosenTheme();
  const accent = useSetting("appearance.accent").value;
  const custom = useSetting("appearance.customTheme").value;
  const textSize = useSetting("appearance.textSize").value;
  const font = useSetting("appearance.font").value;
  const codeFont = useSetting("appearance.codeFont").value;
  const tab = useSetting("code.tabWidth").value;
  useLooks();
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    // The usual size is left to the system component, which can have one of its own.
    if (textSize === "100") style.removeProperty("font-size");
    else style.fontSize = `${textSize}%`;
    for (const [name, chosen, others] of [
      ["--font", font, "var(--font-system)"],
      ["--font-display", font, "var(--font-system-display)"],
      ["--mono", codeFont, "var(--mono-system)"],
    ] as const) {
      if (chosen === "system" || !isFontName(chosen)) style.removeProperty(name);
      else style.setProperty(name, `"${chosen}", ${others}`);
    }
    style.setProperty("--tab", tab);
  }, [textSize, font, codeFont, tab]);
  // Before the page is painted, so that no other colours are seen for a moment.
  useLayoutEffect(() => {
    const { dataset, style } = document.documentElement;
    const own = isHex(accent);
    Object.assign(dataset, { theme: base, palette, accent: own ? "custom" : accent });
    clear(style, OWN);
    let tokens: Record<string, string> = {};
    if (palette === "custom") {
      const colours = readCustom(custom) ?? USUAL_CUSTOM[base];
      tokens = customTokens(colours, own ? accent : (ACCENTS[accent] ?? "#2b5f8f"));
    } else if (own && !palette.startsWith("contrast")) {
      const computed = getComputedStyle(document.documentElement);
      const get = (name: string, otherwise: string) => {
        const value = computed.getPropertyValue(name).trim();
        return isHex(value) ? value : otherwise;
      };
      const usual = USUAL_CUSTOM[base];
      const surface = get("--surface", usual.surface);
      tokens = accentTokens(accent, base, [get("--window", usual.window), surface, get("--panel", surface)], surface);
    }
    for (const [name, value] of Object.entries(tokens)) style.setProperty(name, value);
  }, [base, palette, accent, custom]);
}
