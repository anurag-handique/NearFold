import type { Root, StorageHistory } from "../../bridge/types";
import { formatDay, type Formats } from "../../shared/format";

export type Growth = { rootId: number; fromMs: number; files: number; bytes: number };

export const sum = (numbers: readonly number[]) => numbers.reduce((all, each) => all + each, 0);

/** How each folder changed, for those that were measured at least twice and are still chosen. */
export function growthOf(history: StorageHistory | null, roots: readonly Root[]): Growth[] {
  return roots.flatMap(({ id, displayPath }) => {
    const found = history?.folders.find((folder) => folder.displayPath === displayPath);
    return found ? [{ rootId: id, fromMs: found.fromMs, files: found.files, bytes: found.bytes }] : [];
  });
}

const DAY = 86_400_000;

/** The measurements are taken at scans, so the time between them is seldom 30 days exactly. */
export function since(fromMs: number, formats: Formats, now = Date.now()): string {
  const days = (now - fromMs) / DAY;
  return days > 27 && days < 33 ? "in the past 30 days" : `since ${formatDay(fromMs, formats)}`;
}
