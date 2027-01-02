import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { TextPage } from "../src/bridge/types";
import { CodeText, codeOf } from "../src/features/files/CodeText";
import { languageOf, wordsOf } from "../src/features/files/code-language";

afterEach(cleanup);

const part = (id: number, number: number, text: string, hit?: string): TextPage["items"][number] => ({
  id,
  place: { kind: "lines", number, label: null, confidence: null, inside: null },
  text: hit ? text.split(new RegExp(`(${hit})`)).map((piece) => ({ text: piece, hit: piece === hit })) : [{ text, hit: false }],
});
const toned = (name: string, text: string) => {
  const language = languageOf(name, text);
  if (!language) throw new Error(`${name} is not code`);
  return wordsOf(text, language).map(({ start, end, tone }) => `${tone} ${text.slice(start, end)}`);
};

test("code is recognised by its name or its beginning, and text to read is left alone", () => {
  expect(languageOf("Settings.XML", "")?.name).toBe("XML");
  expect(languageOf("Dockerfile", "")?.name).toBe("Dockerfile");
  expect(languageOf("export.txt", '<?xml version="1.0"?>')?.name).toBe("XML");
  expect(languageOf("page.txt", "\n<!DOCTYPE html>")?.name).toBe("HTML");
  for (const name of ["notes.txt", "notes.md", "list.csv", "today.log", "letter.docx"]) expect(languageOf(name, "Dear all,")).toBeUndefined();
});

test("the words of each kind of code have their colours", () => {
  expect(toned("a.xml", '<a b="1 > 0"><!-- c -->d</a>')).toEqual(["keyword <a", "name b", 'string "1 > 0"', "keyword >", "comment <!-- c -->", "keyword </a", "keyword >"]);
  expect(toned("a.json", '{"a": "b", "c": 12, "d": true}')).toEqual(['name "a"', 'string "b"', 'name "c"', "number 12", 'name "d"', "keyword true"]);
  expect(toned("a.py", "def f(x): # y\n  return 'z'")).toEqual(["keyword def", "comment # y", "keyword return", "string 'z'"]);
  expect(toned("a.ts", "const a = 1; // b\n/* c\n d */")).toEqual(["keyword const", "number 1", "comment // b", "comment /* c\n d */"]);
  expect(toned("a.yml", "a: 5 # b")).toEqual(["name a", "number 5", "comment # b"]);
  expect(toned("a.sql", "SELECT a FROM b")).toEqual(["keyword SELECT", "keyword FROM"]);
});

test("every line has its own number, over parts, blank lines and very long lines", () => {
  const code = codeOf([part(1, 1, "a\n\tb"), part(2, 5, "c"), part(3, 6, "long "), part(4, 6, "line\nlast")]);
  const { container } = render(<CodeText code={code} language={{ name: "C", family: "curly" }} />);
  const lines = [...container.querySelectorAll(".code-line")].map((line) => [
    line.querySelector(".code-number")?.textContent,
    line.querySelector("code")?.textContent,
  ]);
  expect(lines).toEqual([["1", "a"], ["2", "\tb"], ["3", ""], ["4", ""], ["5", "c"], ["6", "long "], ["", "line"], ["7", "last"]]);
});

test("a match is marked over the colours, and nothing in the file is run", () => {
  const source = '<img src="x" onerror="alert(1)">';
  const { container } = render(<CodeText code={codeOf([part(1, 1, source, "src")])} language={{ name: "HTML", family: "markup" }} />);
  expect(container.querySelector("img")).toBeNull();
  expect(container.querySelector("mark")?.textContent).toBe("src");
  expect(container.querySelector("code")?.textContent).toBe(source);
});

test.each([
  ["a.xml", "<"],
  ["a.xml", 'a="'],
  ["a.xml", "<!--"],
  ["a.js", '"'],
  ["a.js", "\\"],
  ["a.js", " "],
  ["a.c", "/*"],
  ["a.py", "'''"],
  ["a.json", "[1,"],
  ["a.json", '"a" '],
  ["a.yml", "a"],
  ["a.yml", "["],
  ["a.yml", " "],
  ["a.css", "-"],
  ["a.css", "1"],
])("a long and hostile text costs little time: %s of %s", (name, piece) => {
  const start = performance.now();
  toned(name, piece.repeat(200_000 / piece.length));
  toned(name, `a${" ".repeat(200_000)}`);
  expect(performance.now() - start).toBeLessThan(1500);
});
