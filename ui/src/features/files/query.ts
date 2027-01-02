import type { Period, SavedChoices, SearchQuery, Sort } from "../../bridge/types";
import { FILE_TYPES } from "../../shared/file-types";

export type Range = { label: string; min?: number; max?: number; period?: Period };

/** What the person has typed and chosen on the Files screen. */
export type FileSearch = {
  text: string;
  /** Look for the text inside documents, not in names. */
  inside: boolean;
  /** Look for documents that are about the text. Never together with `inside`. */
  meaning: boolean;
  type: string | null;
  size: Range | null;
  date: Range | null;
  rootId: number | null;
  /** Null uses the order chosen in Settings. */
  order: { sort: Sort; descending: boolean } | null;
};

export const NO_FILTERS = { type: null, size: null, date: null, rootId: null } as const;
export const NEW_SEARCH: FileSearch = { text: "", inside: false, meaning: false, ...NO_FILTERS, order: null };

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
    { label: "Modified today", min: daysAgo(0), period: "today" },
    { label: "Past 7 days", min: daysAgo(7), period: "week" },
    { label: "Past 30 days", min: daysAgo(30), period: "month" },
    {
      label: "Past year",
      min: new Date(now.getFullYear() - 1, now.getMonth(), now.getDate()).getTime(),
      period: "year",
    },
  ];
}

const mb = (bytes: number) => Number((bytes / MB).toFixed(6));
const day = (ms: number) => new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(ms);

/** "2.5 to 10 MB". */
export function sizeRange(min: number | undefined, max: number | undefined): Range {
  const known = SIZES.find((size) => size.min === min && size.max === max);
  if (known) return known;
  const label =
    min === undefined
      ? `Up to ${mb(max ?? 0)} MB`
      : max === undefined
        ? `${mb(min)} MB or more`
        : `${mb(min)} to ${mb(max)} MB`;
  return { label, ...(min !== undefined && { min }), ...(max !== undefined && { max }) };
}

/** "1 Mar 2025 to 4 Apr 2025". The end is the last moment of its day. */
export function dateRange(min: number | undefined, max: number | undefined): Range {
  const label =
    min === undefined
      ? `Up to ${day(max ?? 0)}`
      : max === undefined
        ? `${day(min)} or later`
        : `${day(min)} to ${day(max)}`;
  return { label, ...(min !== undefined && { min }), ...(max !== undefined && { max }) };
}

export function toSaved({ text, inside, meaning, type, size, date, rootId, order }: FileSearch): SavedChoices {
  const fixed = date?.period ? null : date;
  return {
    text: text.trim(),
    inside,
    meaning,
    type,
    minSize: size?.min ?? null,
    maxSize: size?.max ?? null,
    period: date?.period ?? null,
    modifiedAfterMs: fixed?.min ?? null,
    modifiedBeforeMs: fixed?.max ?? null,
    rootId,
    sort: order?.sort ?? null,
    descending: order?.descending ?? false,
  };
}

/** "Past 7 days" starts from today again, not from the day it was saved. */
export function fromSaved(saved: SavedChoices, now = new Date()): FileSearch {
  const [min, max] = [saved.minSize ?? undefined, saved.maxSize ?? undefined];
  const [after, before] = [saved.modifiedAfterMs ?? undefined, saved.modifiedBeforeMs ?? undefined];
  const period = recentDates(now).find((range) => range.period === saved.period);
  return {
    text: saved.text,
    inside: saved.inside,
    meaning: saved.meaning,
    type: saved.type,
    size: min === undefined && max === undefined ? null : sizeRange(min, max),
    date: period ?? (after === undefined && before === undefined ? null : dateRange(after, before)),
    rootId: saved.rootId,
    order: saved.sort && { sort: saved.sort, descending: saved.descending },
  };
}

/** Newest and largest first; names from A to Z; the best match first. */
export function usualOrder(sort: Sort): { sort: Sort; descending: boolean } {
  return { sort, descending: sort === "size" || sort === "modified" };
}

export function toQuery(search: FileSearch, defaultSort: Sort, choices: Partial<SearchQuery> = {}): SearchQuery {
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
    ...choices,
  };
}
