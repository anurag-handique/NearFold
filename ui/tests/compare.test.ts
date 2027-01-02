import { expect, test } from "vitest";
import type { CompareRow } from "../src/bridge/types";
import { CONTEXT, folded } from "../src/features/storage/Compare";

const side = (number: number) => ({
  passageId: number,
  place: { kind: "lines" as const, number, label: null, confidence: null, inside: null },
  text: [{ text: `line ${number}`, hit: false }],
});
const same = (left: number, right = left): CompareRow => ({ change: null, left: side(left), right: side(right), skipped: 0 });
const count = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, at) => from + at);

test("unchanged lines far from a change are put away, and each side keeps its own numbers", () => {
  // Lines 11 and 12 of the first file are gone from the second.
  const rows: CompareRow[] = [
    ...count(1, 10).map((line) => same(line)),
    { change: 1, left: side(11), right: null, skipped: 0 },
    { change: 1, left: side(12), right: null, skipped: 0 },
    ...count(13, 22).map((line) => same(line, line - 2)),
  ];
  const items = folded(rows, new Set(), false);
  const shown = items.map((item) => (item.kind === "hidden" ? `~${item.count}` : item.numbers.join(" ")));
  expect(shown.slice(0, 5)).toEqual(["~7", "8 8", "9 9", "10 10", "11 "]);
  // The removed block does not put what follows out of step.
  expect(shown).toContain("13 11");
  expect(shown.at(-1)).toBe(`~${10 - CONTEXT}`);

  const opened = folded(rows, new Set(["same 0"]), false);
  expect(opened[0]).toMatchObject({ kind: "line", numbers: [1, 1] });
  expect(folded(rows, new Set(), true)).toHaveLength(rows.length);
});

test("a jump in line numbers is explained as blank lines, which can be opened", () => {
  const rows = [same(1), same(3), { ...same(16, 15), change: 1 }];
  const items = folded(rows, new Set(), false);
  expect(items.map((item) => (item.kind === "hidden" ? `${item.count} ${item.blank}` : item.numbers.join(" ")))).toEqual([
    "1 1",
    "1 true",
    "3 3",
    "12 true",
    "16 15",
  ]);
  const opened = folded(rows, new Set(["blank 1"]), false);
  expect(opened[1]).toMatchObject({ kind: "empty", numbers: [2, 2] });
});
