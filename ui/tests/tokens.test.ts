import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "vitest";

const css = readFileSync(join(import.meta.dirname, "../src/shared/tokens.css"), "utf8");
type Colours = Record<string, string>;
const block = (selector: string): Colours =>
  Object.fromEntries([...(css.split(`\n${selector} {`)[1]?.split("}")[0] ?? "").matchAll(/--([\w-]+): ([^;]+);/g)].map(([, name = "", value = ""]) => [name, value]));
const light = { ...block(":root") };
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

test.each(["blue", "pine", "clay", "graphite", "plum", "berry", "teal", "indigo", "olive", "amber"])("buttons and links can be read in light and dark: %s", (accent) => {
  const own = accent === "blue" ? {} : block(`[data-accent="${accent}"]`);
  const ownDark = accent === "blue" ? {} : block(`[data-accent="${accent}"][data-theme="dark"]`);
  for (const colours of [{ ...light, ...own }, { ...light, ...block('[data-theme="dark"]'), ...ownDark }] as Colours[]) {
    const get = (name: string): string => {
      const value = colours[name] ?? "";
      return value.startsWith("var(--") ? get(value.slice(6, -1)) : value;
    };
    for (const fill of ["accent-fill", "accent-fill-hover", "accent-fill-pressed"]) expect(contrast(get("on-accent"), get(fill)), fill).toBeGreaterThanOrEqual(4.5);
    for (const behind of ["window", "surface", "panel"]) {
      expect(contrast(get("accent-fill"), get(behind)), `button on ${behind}`).toBeGreaterThanOrEqual(3);
      expect(contrast(get("accent"), get(behind)), `link on ${behind}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(get("text"), get(behind)), `text on ${behind}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});
