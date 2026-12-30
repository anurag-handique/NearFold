import { expect, test } from "vitest";
import { SAMPLE_MARKER } from "./sample-core";

const sources = import.meta.glob("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });

/** Only code reachable from src/ is built, so it is enough that nothing there reaches out of it. */
test("the app never uses sample data", () => {
  const files = Object.entries(sources) as [string, string][];
  expect(files.length).toBeGreaterThan(20);
  for (const [name, text] of files) {
    expect(text, name).not.toMatch(/sample-core|\.\.\/(tests|dev)\//);
    expect(text, name).not.toContain(SAMPLE_MARKER);
  }
});

test("only the bridge calls Tauri", () => {
  const callers = Object.entries(sources).filter(([, text]) => /@tauri-apps/.test(String(text)));
  expect(callers.map(([name]) => name)).toEqual(["../src/bridge/core.ts"]);
});
