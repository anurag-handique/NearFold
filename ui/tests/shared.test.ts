import { readdirSync } from "node:fs";
import { join } from "node:path";
import { toAppError } from "../src/bridge/core";
import { expect, test } from "vitest";
import { readDates, readSizes } from "../src/features/files/Filters";
import { MB, NEW_SEARCH, toQuery } from "../src/features/files/query";
import { chooseFormats, formatDate, formatSize, formatTime, formatWhen } from "../src/shared/format";
import { highlight } from "../src/shared/highlight";
import { joinPath, lastPart, pathParts, splitEnd, withinRoot } from "../src/shared/paths";

test("sizes use the units Windows shows", () => {
  expect([0, 1, 1023, 1024, 284 * 1024, 1024 * 1024 - 1, 1.5 * MB].map(formatSize)).toEqual(
    ["0 bytes", "1 byte", "1,023 bytes", "1 KB", "284 KB", "1.0 MB", "1.5 MB"],
  );
});

test("recent times are said in words", () => {
  const now = new Date(2026, 0, 1, 9, 0);
  expect(formatWhen(new Date(2026, 0, 1, 8, 5).getTime(), "fixed", now)).toBe("today at 08:05");
  expect(formatWhen(new Date(2025, 11, 31, 23, 59).getTime(), "fixed", now)).toBe("yesterday at 23:59");
  expect(formatWhen(new Date(2025, 10, 14).getTime(), "fixed", now)).toBe("14 Nov 2025");
});

const marked = (text: string, search: string) =>
  highlight(text, search).map((part) => (part.match ? `[${part.text}]` : part.text)).join("");

test("matches are marked whatever their case, and typed symbols are only text", () => {
  expect(marked("Laptop-Invoice.pdf", "invoice PDF")).toBe("Laptop-[Invoice].[pdf]");
  expect(marked("a.b (1)-[x].txt", "(1)-[x] .")).toBe("a[.]b [(1)-[x]][.]txt");
  expect(marked("notes", "  ")).toBe("notes");
});

test("paths are shortened from the chosen folder", () => {
  const roots = ["D:\\Work", "E:\\", "/home/asha/Docs"];
  expect(withinRoot("D:\\Work\\2025", roots)).toBe("Work\\2025");
  expect(withinRoot("D:\\Workshop", roots)).toBe("D:\\Workshop");
  expect(withinRoot("E:\\Old", roots)).toBe("E:\\Old");
  expect(withinRoot("/home/asha/Docs", roots)).toBe("Docs");
  expect(splitEnd("Work\\A\\B")).toEqual(["Work\\A", "\\B"]);
  expect(joinPath("E:\\", "a/b")).toBe("E:\\a\\b");
  expect(lastPart("E:\\")).toBe("E:");
  expect(pathParts("D:\\A\\B").map((part) => part.text)).toEqual(["D:\\", "A\\", "B"]);
});

test("filters become a query", () => {
  expect(toQuery(NEW_SEARCH, "modified")).toEqual({ text: "", sort: "modified", descending: true });
  const size = readSizes("1.5", "");
  if (typeof size === "string") throw new Error(size);
  expect(size).toEqual({ label: "1.5 MB or more", min: 1.5 * MB });
  expect(toQuery({ ...NEW_SEARCH, size, type: "pdf", rootId: 7 }, "relevance")).toMatchObject({
    minSize: 1.5 * MB,
    extensions: ["pdf"],
    rootId: 7,
  });
  expect(readSizes("5", "2")).toBe("The first size must be the smaller one.");
  expect(readSizes("x", "")).toMatch(/as numbers/);
  const day = readDates("2025-03-01", "2025-03-01");
  if (typeof day === "string") throw new Error(day);
  expect((day.max ?? 0) - (day.min ?? 0)).toBe(86_400_000 - 1);
  expect(readDates("2025-03-02", "2025-03-01")).toMatch(/earlier/);
});

test("every problem becomes a plain sentence", () => {
  expect(toAppError({ code: "NOT_FOUND", message: "Gone." }).message).toBe("Gone.");
  expect(toAppError(new TypeError("x is undefined")).message).not.toContain("undefined");
});

test("dates, the clock and sizes follow what was chosen", () => {
  const evening = new Date(2027, 0, 2, 19, 5).getTime();
  expect((["fixed", "dmy", "mdy", "ymd"] as const).map((formats) => formatDate(evening, formats))).toEqual(["02 Jan 2027", "02/01/2027", "01/02/2027", "2027-01-02"]);
  expect(formatTime(evening, "fixed")).toBe("19:05");
  chooseFormats("12", "decimal");
  expect(formatTime(evening, "fixed")).toMatch(/^7:05\s?pm$/);
  expect([999, 1000, 1_500_000].map(formatSize)).toEqual(["999 bytes", "1 KB", "1.5 MB"]);
  chooseFormats("24", "binary");
  expect(formatTime(evening, "dmy")).toBe("19:05");
  expect(formatSize(1536 * 1024)).toBe("1.5 MiB");
  chooseFormats("system", "windows");
});

test("no two modules differ only in small and large letters, which Windows takes for one file", () => {
  const modules = readdirSync(join(import.meta.dirname, "../src"), { recursive: true, encoding: "utf8" }).filter((name) => /\.tsx?$/.test(name));
  const names = modules.map((name) => name.replace(/\.tsx?$/, "").toLowerCase());
  expect(modules.length).toBeGreaterThan(50);
  expect(names.filter((name, at) => names.indexOf(name) !== at)).toEqual([]);
});
