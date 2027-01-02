import { useEffect, useLayoutEffect, useSyncExternalStore } from "react";
import { ACCENTS, accentTokens, chooseTheme, customTokens, isHex, readCustom, THEMES, USUAL_CUSTOM, type Base, type Chosen } from "../shared/theme";
import { useSetting } from "./context";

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

export function useTextScale(): number {
  return Number(useSetting("appearance.textSize").value) / 100;
}

/** Below this width the details pane opens over the table. Larger text needs a wider window. */
export function useNarrow(): boolean {
  return useMedia(`(width < ${1100 * useTextScale()}px)`);
}

const clear = (style: CSSStyleDeclaration, names: readonly string[]) => names.forEach((name) => style.removeProperty(name));
const OWN = Object.keys(customTokens(USUAL_CUSTOM.light, "#2b5f8f"));

/** Puts the appearance settings on the page, where tokens.css, themes.css and app.css read them. */
export function useAppearance(): void {
  const { base, palette } = useChosenTheme();
  const accent = useSetting("appearance.accent").value;
  const custom = useSetting("appearance.customTheme").value;
  const density = useSetting("appearance.density").value;
  const textSize = useSetting("appearance.textSize").value;
  const reduceMotion = useSetting("appearance.reduceMotion").value;
  useEffect(() => {
    Object.assign(document.documentElement.dataset, { density, textSize, reduceMotion });
  }, [density, textSize, reduceMotion]);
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
