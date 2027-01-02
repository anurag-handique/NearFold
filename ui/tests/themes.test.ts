import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

const tokens = readFileSync("src/shared/tokens.css", "utf8");
const themes = readFileSync("src/shared/themes.css", "utf8");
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
  ["blue", "pine", "clay", "graphite"].map((accent) => [name, base, accent]),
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
