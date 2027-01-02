import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";
import { ACCENTS, accentTokens, chooseTheme, customTokens, isDay, readCustom, THEMES, USUAL_CUSTOM, writeCustom } from "../src/shared/theme";

const tokens = readFileSync(join(import.meta.dirname, "../src/shared/tokens.css"), "utf8");
const themes = readFileSync(join(import.meta.dirname, "../src/shared/themes.css"), "utf8");
type Colours = Record<string, string>;
const values = (body: string): Colours =>
  Object.fromEntries([...body.matchAll(/--([\w-]+): ([^;]+);/g)].map(([, name = "", value = ""]) => [name, value]));
const block = (css: string, selector: string): Colours => values(css.split(`\n${selector} {`)[1]?.split("}")[0] ?? "");
const brightness = (colour: string) => {
  const [red = 0, green = 0, blue = 0] = [1, 3, 5].map((at) => {
    const part = parseInt(colour.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};
const contrast = (one: string, other: string) => {
  const [low = 0, high = 0] = [brightness(one), brightness(other)].toSorted((a, b) => a - b);
  return (high + 0.05) / (low + 0.05);
};
/** `color-mix(in srgb, one 18%, other)` as tokens.css and themes.css write it. */
const mix = (one: string, other: string, share: number) =>
  `#${[1, 3, 5].map((at) => Math.round(parseInt(one.slice(at, at + 2), 16) * share + parseInt(other.slice(at, at + 2), 16) * (1 - share)).toString(16).padStart(2, "0")).join("")}`;

const LIGHT = ["paper", "sand", "snow", "contrast-light"];
const DARK = ["midnight", "slate", "forest", "plum", "ember", "contrast-dark"];
const cases = [...LIGHT.map((name) => [name, "light"]), ...DARK.map((name) => [name, "dark"])].flatMap(([name = "", base = ""]) =>
  Object.keys(ACCENTS).map((accent) => [name, base, accent]),
);

test.each(cases)("%s can be read (%s, %s)", (name, base, accent) => {
  const dark = base === "dark";
  const high = name.startsWith("contrast");
  const own = high ? block(themes, `[data-palette="${name}"][data-theme="${base}"]`) : block(themes, `[data-palette="${name}"]`);
  expect(own.window, "the theme is in themes.css").toBeDefined();
  const colours: Colours = {
    ...block(tokens, ":root"),
    ...(dark ? block(tokens, '[data-theme="dark"]') : {}),
    ...(accent === "blue" ? {} : block(tokens, `[data-accent="${accent}"]`)),
    ...(accent !== "blue" && dark ? block(tokens, `[data-accent="${accent}"][data-theme="dark"]`) : {}),
    ...own,
  };
  const get = (token: string): string => {
    const value = colours[token] ?? "";
    return value.startsWith("var(--") ? get(value.slice(6, -1)) : value;
  };
  const selected = high ? get("accent-soft") : mix(get("accent"), get("surface"), 0.18);
  for (const behind of ["window", "rail", "surface", "panel", "surface-hover"]) {
    for (const text of ["text", "text-muted"]) expect(contrast(get(text), get(behind)), `${text} on ${behind}`).toBeGreaterThanOrEqual(4.5);
  }
  for (const behind of ["window", "surface", "panel"]) {
    expect(contrast(get("accent"), get(behind)), `link on ${behind}`).toBeGreaterThanOrEqual(4.5);
    expect(contrast(get("accent-fill"), get(behind)), `button on ${behind}`).toBeGreaterThanOrEqual(3);
    expect(contrast(get("control-border"), get(behind)), `control edge on ${behind}`).toBeGreaterThanOrEqual(3);
    for (const status of ["success", "warning", "danger"]) expect(contrast(get(status), get(behind)), `${status} on ${behind}`).toBeGreaterThanOrEqual(4.5);
  }
  expect(contrast(get("text"), selected), "text on a selected row").toBeGreaterThanOrEqual(4.5);
});

test("each small picture shows the colours of its theme", () => {
  for (const { id, picture } of THEMES) {
    if (id === "light" || id === "dark") continue;
    const own = id.startsWith("contrast") ? block(themes, `[data-palette="${id}"][data-theme="${id.slice(9)}"]`) : block(themes, `[data-palette="${id}"]`);
    expect([own.rail, own.surface, own.border], id).toEqual([picture.rail, picture.page, picture.line]);
  }
});

const settings = { theme: "system", day: "sand", night: "midnight", hours: "07:00-19:00", custom: "none" };

test("the system and the clock choose between the day and night themes", () => {
  const noon = new Date(2027, 0, 2, 12, 0);
  expect(chooseTheme(settings, false, noon)).toEqual({ base: "light", palette: "sand" });
  expect(chooseTheme(settings, true, noon)).toEqual({ base: "dark", palette: "midnight" });
  expect(chooseTheme({ ...settings, theme: "times" }, true, noon).palette).toBe("sand");
  expect(chooseTheme({ ...settings, theme: "dark" }, false, noon)).toEqual({ base: "dark", palette: "" });
  expect(isDay("22:00-06:00", new Date(2027, 0, 2, 23, 0))).toBe(true);
  expect(isDay("22:00-06:00", noon)).toBe(false);
});

test("an own theme is written and read back, and anything else is refused", () => {
  expect(readCustom(writeCustom(USUAL_CUSTOM.dark))).toEqual(USUAL_CUSTOM.dark);
  expect(readCustom("dark #000000")).toBeNull();
  expect(readCustom("blue #000000 #000000 #000000 #000000 #000000")).toBeNull();
});

const EXTREMES = ["#000000", "#ffffff", "#777777", "#ff0000", "#ffff00", "#00ff00", "#0000ff"];

test.each(["light", "dark"] as const)("an own %s theme can be read whatever colours are picked", (base) => {
  for (const ground of EXTREMES) {
    for (const ink of EXTREMES) {
      const made = customTokens({ base, window: ground, surface: ink, text: ground, border: ink, selection: ink }, ink);
      const get = (name: string) => made[`--${name}`] ?? "";
      for (const behind of ["window", "surface", "panel"]) {
        for (const front of ["text", "text-muted", "accent", "danger"]) expect(contrast(get(front), get(behind)), `${front} ${ground} ${ink}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(get("control-border"), get(behind))).toBeGreaterThanOrEqual(3);
      }
      expect(contrast(get("on-accent"), get("accent-fill")), `button ${ground} ${ink}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(get("text"), get("accent-soft")), `selection ${ground} ${ink}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});

test("any accent colour is readable on every theme", () => {
  for (const { id, base, picture } of THEMES) {
    for (const colour of EXTREMES) {
      const made = accentTokens(colour, base, [picture.page], picture.page);
      expect(contrast(made["--accent"] ?? "", picture.page), `${id} ${colour}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(made["--on-accent"] ?? "", made["--accent-fill"] ?? ""), `${id} ${colour}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});

test.each([...cases.filter(([, , accent]) => accent === "blue").map(([name = "", base = ""]) => [name, base]), ["", "light"], ["", "dark"]])("vivid code can be read on %s %s", (name = "", base = "") => {
  const looks = readFileSync(join(import.meta.dirname, "../src/app/looks.css"), "utf8");
  const dark = base === "dark";
  const code = block(looks, `[data-code-colours="vivid"]${dark ? '[data-theme="dark"]' : ""}`);
  const selector = name.startsWith("contrast") ? `[data-palette="${name}"][data-theme="${base}"]` : `[data-palette="${name}"]`;
  const colours: Colours = { ...block(tokens, ":root"), ...(dark ? block(tokens, '[data-theme="dark"]') : {}), ...(name ? block(themes, selector) : {}) };
  expect(Object.keys(code)).toHaveLength(4);
  for (const [part, colour] of Object.entries(code)) {
    for (const behind of ["surface", "panel", "surface-hover"]) expect(contrast(colour, colours[behind] ?? ""), `${part} on ${behind}`).toBeGreaterThanOrEqual(4.5);
  }
});
