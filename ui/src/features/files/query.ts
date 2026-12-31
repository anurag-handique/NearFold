import type { SearchQuery, Sort } from "../../bridge/types";
import { FILE_TYPES } from "../../shared/file-types";

export type Range = { label: string; min?: number; max?: number };

/** What the person has typed and chosen on the Files screen. */
export type FileSearch = {
  text: string;
  /** Look for the text inside documents, not in names. */
  inside: boolean;
  type: string | null;
  size: Range | null;
  date: Range | null;
  rootId: number | null;
  /** Null uses the order chosen in Settings. */
  order: { sort: Sort; descending: boolean } | null;
};

export const NO_FILTERS = { type: null, size: null, date: null, rootId: null } as const;
export const NEW_SEARCH: FileSearch = { text: "", inside: false, ...NO_FILTERS, order: null };

export function hasFilters(search: FileSearch): boolean {
  return search.type !== null || search.size !== null || search.date !== null || search.rootId !== null;
}

export const MB = 1024 * 1024;
export const SIZES: readonly Range[] = [
  { label: "Under 1 MB", max: MB - 1 },
  { label: "1 to 100 MB", min: MB, max: 100 * MB },
  { label: "Over 100 MB", min: 100 * MB + 1 },
];

export function recentDates(now = new Date()): Range[] {
  const daysAgo = (days: number) =>
    new Date(now.getFullYear(), now.getMonth(), now.getDate() - days).getTime();
  return [
    { label: "Modified today", min: daysAgo(0) },
    { label: "Past 7 days", min: daysAgo(7) },
    { label: "Past 30 days", min: daysAgo(30) },
    { label: "Past year", min: new Date(now.getFullYear() - 1, now.getMonth(), now.getDate()).getTime() },
  ];
}

/** Newest and largest first; names from A to Z; the best match first. */
export function usualOrder(sort: Sort): { sort: Sort; descending: boolean } {
  return { sort, descending: sort === "size" || sort === "modified" };
}

export function toQuery(search: FileSearch, defaultSort: Sort): SearchQuery {
  const { text, type, size, date, rootId, order } = search;
  const extensions = FILE_TYPES.find((each) => each.id === type)?.extensions;
  return {
    text,
    ...(order ?? usualOrder(defaultSort)),
    ...(extensions && { extensions }),
    ...(size?.min !== undefined && { minSize: size.min }),
    ...(size?.max !== undefined && { maxSize: size.max }),
    ...(date?.min !== undefined && { modifiedAfterMs: date.min }),
    ...(date?.max !== undefined && { modifiedBeforeMs: date.max }),
    ...(rootId !== null && { rootId }),
  };
}
