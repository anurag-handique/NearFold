import type { SearchQuery } from "../../bridge/types";

const MB = 1024 * 1024;
const DAY = 24 * 60 * 60 * 1000;

export const TYPES = {
  documents: {
    label: "Documents",
    extensions:
      "pdf doc docx odt rtf txt md xls xlsx ods csv ppt pptx odp epub".split(" "),
  },
  pictures: {
    label: "Pictures",
    extensions: "jpg jpeg png gif bmp webp heic tif tiff svg raw cr2 nef psd".split(" "),
  },
  media: {
    label: "Music and video",
    extensions: "mp3 wav flac m4a aac ogg wma mp4 mkv mov avi wmv webm m4v".split(" "),
  },
  archives: {
    label: "Archives",
    extensions: "zip 7z rar tar gz bz2 xz iso".split(" "),
  },
  code: {
    label: "Code",
    extensions:
      "js jsx ts tsx py rs c h cpp hpp cs java kt go rb php html css json xml yml yaml toml sql sh ps1".split(
        " ",
      ),
  },
} as const;

export const SIZES = {
  small: { label: "Under 1 MB", maxSize: MB - 1 },
  medium: { label: "1 to 100 MB", minSize: MB, maxSize: 100 * MB },
  large: { label: "Over 100 MB", minSize: 100 * MB + 1 },
} as const;

export const DATES = {
  week: { label: "Last 7 days", days: 7 },
  month: { label: "Last 30 days", days: 30 },
  year: { label: "Last 12 months", days: 365 },
} as const;

/** An empty choice means "any". */
export type Filters = {
  type: keyof typeof TYPES | "";
  size: keyof typeof SIZES | "";
  date: keyof typeof DATES | "";
  rootId: number | "";
};

export const NO_FILTERS: Filters = { type: "", size: "", date: "", rootId: "" };

type FilterQuery = Omit<SearchQuery, "text" | "sort" | "descending" | "cursor">;

export function filterQuery(filters: Filters, now: number): FilterQuery {
  const query: FilterQuery = {};
  if (filters.type) query.extensions = [...TYPES[filters.type].extensions];
  if (filters.size) {
    const { label: _label, ...limits } = SIZES[filters.size];
    Object.assign(query, limits);
  }
  if (filters.date) query.modifiedAfterMs = now - DATES[filters.date].days * DAY;
  if (filters.rootId !== "") query.rootId = filters.rootId;
  return query;
}
