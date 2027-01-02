/* Which theme is in use, and the colours worked out for a person's own colours.
   No imports, so that it can be run and tested on its own. */

export type Base = "light" | "dark";

/** What a small picture of a theme shows. tests/themes.test.ts keeps these the same as themes.css. */
type Picture = { rail: string; page: string; line: string; accent: string };
type Theme = { id: string; label: string; base: Base; picture: Picture };

const theme = (id: string, label: string, base: Base, rail: string, page: string, line: string, accent = base === "light" ? "#2b5f8f" : "#8cbbe6"): Theme => ({
  id,
  label,
  base,
  picture: { rail, page, line, accent },
});

export const THEMES: readonly Theme[] = [
  theme("light", "Neofile Light", "light", "#e9ebed", "#ffffff", "#d8dce0"),
  theme("paper", "Paper", "light", "#ece7dc", "#fffdf7", "#ddd6c7"),
  theme("sand", "Sand", "light", "#e6dac2", "#f9f3e6", "#d6c8aa"),
  theme("snow", "Snow", "light", "#e2ebf3", "#fbfdff", "#d0dce8"),
  theme("dark", "Neofile Dark", "dark", "#151719", "#232629", "#383d42"),
  theme("midnight", "Midnight", "dark", "#000000", "#0d0e10", "#272b30"),
  theme("slate", "Slate", "dark", "#161b23", "#252d39", "#3b4657"),
  theme("forest", "Forest", "dark", "#111915", "#1e2a23", "#34463b"),
  theme("plum", "Plum", "dark", "#19141f", "#2a2233", "#453a52"),
  theme("ember", "Ember", "dark", "#1b1614", "#2c2521", "#483d36"),
  theme("contrast-light", "High contrast light", "light", "#ffffff", "#ffffff", "#000000", "#00359e"),
  theme("contrast-dark", "High contrast dark", "dark", "#000000", "#000000", "#ffffff", "#ffd60a"),
];

/** The colour a person picks from for each ready accent. */
export const ACCENTS: Readonly<Record<string, string>> = {
  blue: "#2b5f8f",
  pine: "#2a6658",
  clay: "#8f4a2b",
  graphite: "#3d4650",
  plum: "#6b3fa0",
  berry: "#9c2f5f",
  teal: "#0f6570",
  indigo: "#3f4bb0",
  olive: "#55661c",
  amber: "#8a5a00",
};

const HEX = /^#[0-9a-f]{6}$/;
export const isHex = (value: string) => HEX.test(value);

export type Custom = { base: Base; window: string; surface: string; text: string; border: string; selection: string };
const CUSTOM_KEYS = ["window", "surface", "text", "border", "selection"] as const;

export const USUAL_CUSTOM: Record<Base, Custom> = {
  light: { base: "light", window: "#f3f4f5", surface: "#ffffff", text: "#1b1f24", border: "#d8dce0", selection: "#e1ebf5" },
  dark: { base: "dark", window: "#1b1d20", surface: "#232629", text: "#eceef0", border: "#383d42", selection: "#263b50" },
};

/** "dark #1b1d20 #232629 #eceef0 #383d42 #263b50", or null for anything else. */
export function readCustom(value: string): Custom | null {
  const [base, ...colours] = value.split(" ");
  if ((base !== "light" && base !== "dark") || colours.length !== 5 || !colours.every(isHex)) return null;
  const [window = "", surface = "", text = "", border = "", selection = ""] = colours;
  return { base, window, surface, text, border, selection };
}

export const writeCustom = (custom: Custom) => [custom.base, ...CUSTOM_KEYS.map((key) => custom[key])].join(" ");

export type ThemeSettings = { theme: string; day: string; night: string; hours: string; custom: string };
export type Chosen = { base: Base; palette: string };

const minutes = (time: string) => Number(time.slice(0, 2)) * 60 + Number(time.slice(3));

/** Whether the clock is inside "07:00-19:00", which may run over midnight. */
export function isDay(hours: string, now: Date): boolean {
  const [start = 0, end = 0] = hours.split("-").map(minutes);
  const at = now.getHours() * 60 + now.getMinutes();
  return start < end ? at >= start && at < end : at >= start || at < end;
}

export function chooseTheme(settings: ThemeSettings, systemDark: boolean, now: Date): Chosen {
  let id = settings.theme;
  if (id === "system") id = systemDark ? settings.night : settings.day;
  else if (id === "times") id = isDay(settings.hours, now) ? settings.day : settings.night;
  if (id === "custom") return { base: readCustom(settings.custom)?.base ?? "light", palette: "custom" };
  const found = THEMES.find((each) => each.id === id);
  if (!found) return { base: systemDark ? "dark" : "light", palette: "" };
  return { base: found.base, palette: id === "light" || id === "dark" ? "" : id };
}

const channels = (colour: string) => [1, 3, 5].map((at) => parseInt(colour.slice(at, at + 2), 16));

function brightness(colour: string): number {
  const [red = 0, green = 0, blue = 0] = channels(colour).map((channel) => {
    const part = channel / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

export function contrast(one: string, other: string): number {
  const [low = 0, high = 0] = [brightness(one), brightness(other)].toSorted((a, b) => a - b);
  return (high + 0.05) / (low + 0.05);
}

/** `share` of `one`, the rest of `other`. */
export function mix(one: string, other: string, share: number): string {
  const others = channels(other);
  return `#${channels(one)
    .map((channel, at) => Math.round(channel * share + (others[at] ?? 0) * (1 - share)).toString(16).padStart(2, "0"))
    .join("")}`;
}

/** The colour itself if it passes, and otherwise moved towards `end` until it does. */
function until(colour: string, end: string, passes: (colour: string) => boolean): string {
  for (let share = 1; share > 0; share -= 0.02) {
    const next = mix(colour, end, share);
    if (passes(next)) return next;
  }
  return end;
}

const against = (colours: readonly string[], ratio: number) => (colour: string) => colours.every((behind) => contrast(colour, behind) >= ratio);
const ends = (base: Base) => (base === "light" ? { away: "#000000", near: "#ffffff" } : { away: "#ffffff", near: "#000000" });

/** The tokens of one accent colour, readable on the given backgrounds. */
export function accentTokens(colour: string, base: Base, backgrounds: readonly string[], surface: string): Record<string, string> {
  const { away } = ends(base);
  const accent = until(colour, away, against(backgrounds, 4.5));
  // A button with white on it that still stands out; where no shade does both, the accent with black or white on it.
  const whiteFill = [colour, until(colour, "#000000", against(["#ffffff"], 4.5)), until(colour, "#ffffff", against(backgrounds, 3))].find((fill) => against(["#ffffff"], 4.5)(fill) && against(backgrounds, 3)(fill));
  const fill = whiteFill ?? accent;
  const onAccent = whiteFill || contrast(fill, "#ffffff") >= contrast(fill, "#000000") ? "#ffffff" : "#000000";
  const deeper = onAccent === "#ffffff" ? "#000000" : "#ffffff";
  return {
    "--accent": accent,
    "--accent-hover": mix(accent, away, 0.85),
    "--accent-pressed": mix(accent, away, 0.7),
    "--accent-soft": mix(accent, surface, 0.18),
    "--accent-fill": fill,
    "--accent-fill-hover": mix(fill, deeper, 0.9),
    "--accent-fill-pressed": mix(fill, deeper, 0.8),
    "--on-accent": onAccent,
  };
}

const STATUS: Record<Base, Record<string, string>> = {
  light: { "--success": "#2c6a3d", "--warning": "#825200", "--danger": "#a8302a" },
  dark: { "--success": "#86c795", "--warning": "#e0b060", "--danger": "#f09a92" },
};

/** Every token of a person's own theme. Colours that could not be read are moved until they can. */
export function customTokens(custom: Custom, accent: string): Record<string, string> {
  const { base } = custom;
  const { away, near } = ends(base);
  // A light theme keeps light backgrounds and a dark one dark backgrounds, or no text colour could work on both.
  const ground = (colour: string) =>
    until(colour, near, (next) => (base === "light" ? brightness(next) >= 0.65 : brightness(next) <= 0.06));
  const window = ground(custom.window);
  const surface = ground(custom.surface);
  const rail = ground(mix(window, custom.text, 0.96));
  const panel = ground(mix(surface, window, 0.5));
  const hover = ground(mix(surface, custom.text, 0.95));
  const all = [window, surface, rail, panel, hover];
  const text = until(custom.text, away, against(all, 7));
  const accents = accentTokens(accent, base, [window, surface, panel], surface);
  const selection = until(custom.selection, surface, against([text], 4.5));
  return {
    "--window": window,
    "--rail": rail,
    "--surface": surface,
    "--panel": panel,
    "--surface-hover": hover,
    "--border": custom.border,
    "--control-border": until(custom.border, away, against([window, surface, panel], 3)),
    "--text": text,
    "--text-muted": until(mix(text, window, 0.72), away, against(all, 4.5)),
    ...Object.fromEntries(Object.entries(STATUS[base]).map(([name, colour]) => [name, until(colour, away, against([window, surface, panel], 4.5))])),
    ...accents,
    "--accent-soft": selection,
  };
}
