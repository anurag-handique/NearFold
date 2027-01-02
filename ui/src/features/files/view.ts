import type { FileRow, GroupBy, Root, SavedChoices, Sort } from "../../bridge/types";
import { shownOf, USUAL } from "../../shared/arrange";
import { fileTypeName } from "../../shared/file-types";

export type Order = { sort: Sort; descending: boolean };

// Columns

export const COLUMNS = ["folder", "type", "size", "modified"] as const;
export type Column = (typeof COLUMNS)[number];
/** The type is there to choose, and not shown at first. */
const USUAL_COLUMNS = "folder -type size modified";
const ALL_COLUMNS = COLUMNS.join(" ");

/** The setting as `Arrange` reads it, where "usual" means that everything is shown. */
export const columnsText = (value: string): string => (value === USUAL ? USUAL_COLUMNS : value);
export const columnsSetting = (text: string): string => (text === USUAL ? ALL_COLUMNS : text === USUAL_COLUMNS ? USUAL : text);
/** The columns beside the name, which is always the first. */
export const shownColumns = (value: string): Column[] => shownOf(columnsText(value), COLUMNS);

/** Widths as stored, in pixels at a text size of 100%. */
export type Widths = Partial<Record<Column, number>>;
export const WIDTHS = { usual: "auto", min: 48, most: 1200 };

export function readWidths(value: string): Widths {
  const widths: Widths = {};
  for (const part of value.split(" ")) {
    const [name, width] = part.split(":");
    const column = COLUMNS.find((each) => each === name);
    if (column && Number(width) >= WIDTHS.min) widths[column] = Number(width);
  }
  return widths;
}

export const writeWidths = (widths: Widths): string =>
  COLUMNS.flatMap((column) => (widths[column] ? [`${column}:${Math.round(widths[column])}`] : [])).join(" ") || WIDTHS.usual;

// The order of each folder

export function readSorts(value: string): Map<number, Order> {
  const sorts = new Map<number, Order>();
  for (const part of value === "none" ? [] : value.split(" ")) {
    const [folder, sort, way] = part.split(":");
    if (folder && sort) sorts.set(Number(folder), { sort: sort as Sort, descending: way === "down" });
  }
  return sorts;
}

export const writeSorts = (sorts: ReadonlyMap<number, Order>): string =>
  [...sorts].map(([folder, { sort, descending }]) => `${folder}:${sort}:${descending ? "down" : "up"}`).join(" ") || "none";

// What is remembered as a list

export function readList<T>(value: string): T[] {
  if (value === "none") return [];
  try {
    const list: unknown = JSON.parse(value);
    return Array.isArray(list) ? (list as T[]) : [];
  } catch {
    return [];
  }
}
export const writeList = (list: readonly unknown[]): string => (list.length === 0 ? "none" : JSON.stringify(list));

export function readFilters(value: string): SavedChoices | null {
  try {
    return value === "none" ? null : (JSON.parse(value) as SavedChoices);
  } catch {
    return null;
  }
}

const MOST_RECENT = 20;
/** The newest first, each text once. */
export const withRecent = (list: readonly string[], text: string): string[] => [text, ...list.filter((each) => each !== text)].slice(0, MOST_RECENT);

// Groups

/** The name of the group a file is in. The core puts files of one group together, with the same limits. */
export function groupName(file: FileRow, group: GroupBy, now = new Date()): string {
  if (group === "type") return file.extension ? fileTypeName(file.extension) : "No type";
  if (group === "folder") return file.displayFolder;
  if (group === "none") return "";
  if (file.modifiedMs === null) return "No date";
  const since = (days: number) => new Date(now.getFullYear(), now.getMonth(), now.getDate() - days).getTime();
  if (file.modifiedMs >= since(0)) return "Today";
  if (file.modifiedMs >= since(1)) return "Yesterday";
  if (file.modifiedMs >= since(6)) return "Past 7 days";
  if (file.modifiedMs >= since(29)) return "Past 30 days";
  return file.modifiedMs >= new Date(now.getFullYear(), 0, 1).getTime() ? "Earlier this year" : "Older";
}

export type Shown = { heading: string; key: string } | { files: readonly FileRow[]; from: number; key: string };

/** What the list shows from top to bottom: headings, and lines of `across` files each. */
export function toLines(rows: readonly FileRow[], group: GroupBy, across: number, now = new Date()): Shown[] {
  const lines: Shown[] = [];
  let start = 0;
  while (start < rows.length) {
    const first = rows[start]!;
    const heading = groupName(first, group, now);
    let end = group === "none" ? rows.length : start + 1;
    while (end < rows.length && groupName(rows[end]!, group, now) === heading) end += 1;
    if (group !== "none") lines.push({ heading, key: `head ${first.id}` });
    for (let from = start; from < end; from += across) {
      lines.push({ files: rows.slice(from, Math.min(from + across, end)), from, key: String(rows[from]!.id) });
    }
    start = end;
  }
  return lines;
}

/** The file above or below in a list of pictures: the same place in the next line, or its last file. */
export function nextLine(lines: readonly Shown[], at: number, step: 1 | -1): number {
  const files = lines.filter((line) => "files" in line);
  const line = files.findIndex(({ from, files: here }) => at >= from && at < from + here.length);
  const next = files[line + step];
  return next ? next.from + Math.min(at - files[line]!.from, next.files.length - 1) : at;
}

// The right-click menu

export const FILE_MENU = ["open", "reveal", "copy", "groups", "details"] as const;

/** Whether a folder is still there, so that its order is worth keeping. */
export const knownFolders = (sorts: ReadonlyMap<number, Order>, roots: readonly Root[]): Map<number, Order> =>
  new Map([...sorts].filter(([folder]) => roots.some(({ id }) => id === folder)));

/** Files that the core can draw a small picture of. */
export const hasPicture = (file: Pick<FileRow, "extension" | "missing" | "cloudOnly">): boolean =>
  ["jpg", "jpeg", "png", "pdf"].includes(file.extension) && !file.missing && !file.cloudOnly;
