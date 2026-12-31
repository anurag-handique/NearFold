// The shapes the core sends and accepts. Kept in step with docs/CONTRACTS.md and crates/core/src/types.rs.

export type Page<T> = { items: T[]; nextCursor: string | null };

export type Root = {
  id: number;
  displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;
  files: number;
};

/** What a file with settings would change. Nothing has changed yet. */
export type ImportPreview = {
  id: number;
  changes: {
    key: string;
    from: string;
    to: string;
    /** It hides or protects less than now, so it needs the person's agreement. */
    weaker: boolean;
  }[];
  /** Skip rules that would be added. */
  rules: { kind: ExclusionKind; pattern: string }[];
};

export type ScanJob = {
  id: number;
  /** "copies" and "texts" are about every folder, and their `rootId` is 0. "texts" reads documents. "meaning" prepares them for search by meaning. "moves" moves approved files. */
  kind: "scan" | "copies" | "texts" | "meaning" | "moves";
  rootId: number;
  /** One job runs at a time. The others are "queued" and start by themselves. */
  state: "queued" | "running" | "paused" | "completed" | "cancelled" | "failed" | "interrupted";
  filesSeen: number;
  /** How many files there are to compare or read. Null for a scan, and until it is known. */
  filesTotal: number | null;
  bytesSeen: number;
  /** Everything skipped, links included. */
  errors: number;
  startedMs: number;
  finishedMs: number | null;
  /** Relative to the chosen folder and empty for that folder itself. Null when no scan is running. */
  currentFolder: string | null;
  /** Why it is paused, when the person did not do that. Resuming it lets work go on until the cause is over. */
  held: "quietHours" | "fullScreen" | null;
};

export type ScanError = { id: number; path: string; reason: string };

export type ExclusionKind = "path" | "dir_name" | "extension";
export type Exclusion = {
  id: number;
  /** `null` applies to every folder. */
  rootId: number | null;
  kind: ExclusionKind;
  pattern: string;
};

export type Sort = "relevance" | "name" | "size" | "modified";
export type SearchQuery = {
  text: string;
  rootId?: number;
  extensions?: readonly string[];
  minSize?: number;
  maxSize?: number;
  modifiedAfterMs?: number;
  modifiedBeforeMs?: number;
  sort: Sort;
  descending: boolean;
  cursor?: string;
  limit?: number;
};

export type Period = "today" | "week" | "month" | "year";

/** What was chosen on the Files screen, as it is saved. */
export type SavedChoices = {
  text: string;
  inside: boolean;
  meaning: boolean;
  type: string | null;
  minSize: number | null;
  maxSize: number | null;
  /** Counted back from the day of the search. */
  period: Period | null;
  /** Fixed dates, only without a period. */
  modifiedAfterMs: number | null;
  modifiedBeforeMs: number | null;
  rootId: number | null;
  sort: Sort | null;
  descending: boolean;
};

export type SavedSearch = {
  id: number;
  name: string;
  search: SavedChoices;
  /** It was limited to a folder that is no longer in Nearfold. */
  folderGone: boolean;
};

/** Bookmarks and notes are lists that are there by themselves. They cannot be made, renamed or deleted. */
export type GroupKind = "tag" | "collection" | "bookmarks" | "notes";

export type FileGroup = {
  id: number;
  kind: GroupKind;
  name: string;
  /** Files in it that are still there. */
  files: number;
};

export type SimilarFile = {
  file: FileRow;
  /** Wording in common with the first file: an estimate, unless the text is the same. */
  percent: number;
  sameText: boolean;
  /** The names differ only in numbers and words such as "final". */
  sameName: boolean;
};

/** A document and later ones that are likely to be related to it. */
export type SimilarGroup = { file: FileRow; others: SimilarFile[]; more: number };

export type CompareSide = { passageId: number; place: Place; text: TextPart[] };

export type CompareRow = {
  /** The number of the change this belongs to. Null: the same on both sides. */
  change: number | null;
  left: CompareSide | null;
  right: CompareSide | null;
  /** Without sides: how many equal pieces are left out here. */
  skipped: number;
};

export type Comparison = {
  left: FileRow;
  right: FileRow;
  changes: number;
  rows: CompareRow[];
  cut: boolean;
  partial: boolean;
};

export type EmptyFolder = { id: number; displayPath: string };

export type GroupFile = { file: FileRow; addedMs: number; note: string | null };

export type FileRow = {
  id: number;
  name: string;
  displayFolder: string;
  extension: string;
  size: number;
  modifiedMs: number | null;
  /** The drive could not be reached at the last scan. */
  missing: boolean;
  cloudOnly: boolean;
};

export type FileDetails = FileRow & {
  createdMs: number | null;
  /** False for programs and scripts, which can only be shown in their folder. */
  openable: boolean;
  /** Other files known to have the same contents. */
  copies: number;
  /** Null when its text was not read. */
  text: { problem: string | null; partial: boolean } | null;
  /** What is inside it can be listed. */
  archive: boolean;
  /** Its tags and collections. Their files are not counted here. */
  groups: FileGroup[];
  bookmarked: boolean;
  note: string | null;
};

/** A file or folder inside an archive. The names come from the archive. */
export type ArchiveRow = {
  name: string;
  extension: string;
  folder: boolean;
  /** Unpacked, as the archive claims. For a folder, everything below it. */
  size: number;
  files: number;
  /** Local time where it was packed, without a time zone. */
  modified: string | null;
  note: "nested" | "password" | "link" | "unsafe_name" | null;
};

export type ArchivePage = {
  /** Why it could not be listed. Everything else is empty then. */
  problem: string | null;
  items: ArchiveRow[];
  nextCursor: string | null;
  /** In the whole archive. */
  files: number;
  size: number;
  /** It holds other archives, which were not opened. */
  nested: boolean;
  complete: boolean;
};

/** Where something is in a document. The label comes from the document. */
export type Place = {
  kind: "page" | "slide" | "slideNotes" | "sheet" | "row" | "section" | "note" | "lines";
  number: number | null;
  label: string | null;
  /** From 0 to 100, for text read from a picture. */
  confidence: number | null;
};

export type TextPart = { text: string; hit: boolean };

export type ContentHit = { id: number; file: FileRow; place: Place; snippet: TextPart[] };

export type TextPage = {
  items: { id: number; place: Place; text: TextPart[] }[];
  hasEarlier: boolean;
  hasLater: boolean;
};

export type TextSummary = {
  /** Documents whose text can be searched. */
  read: number;
  /** Those of them with some of the text missing. */
  partial: number;
  problems: number;
  /** Scanned pages can be read, if the person chooses it. */
  scans: boolean;
};

export type MeaningSummary = {
  /** Switched on, together with the search inside documents. */
  on: boolean;
  /** A model file for it is there. */
  model: boolean;
  /** Documents with text, and those of them that can be found by meaning. */
  documents: number;
  ready: number;
};

export type AiModel = {
  /** The checksum of the only file that is accepted under this name. */
  id: string;
  name: string;
  maker: string;
  file: string;
  licence: string;
  size: number;
  purpose: "answers" | "search";
  here: boolean;
  /** Its copy was changed or damaged from outside. */
  broken: boolean;
};

export type AiStatus = {
  models: AiModel[];
  adding: { name: string; checking: boolean; done: number; total: number } | null;
  /** Why the last file was not added. */
  problem: string | null;
};

/** A model file that the person chose. Nothing has been copied yet. */
export type ChosenModel = {
  id: number;
  name: string;
  purpose: AiModel["purpose"];
  size: number;
  licence: string;
  folder: string;
  free: number | null;
  enoughSpace: boolean;
};

/** The last question. An answer is in it only after it was checked against its sources. */
export type Question = {
  id: number;
  question: string;
  state: "searching" | "starting" | "answering" | "answered" | "notEnough" | "failed";
  model: string | null;
  /** Plain text. The numbers are those of the sources, at least one each. */
  statements: { text: string; sources: number[] }[];
  sources: { number: number; passageId: number; file: FileRow; place: Place; quote: string }[];
  /** A fixed word for why there is no answer. */
  why: string | null;
  /** Where to look instead. */
  closest: { passageId: number; file: FileRow; place: Place }[];
  problem: string | null;
};

export type DuplicateSummary = {
  checkedMs: number | null;
  /** Files were added or changed since the last check. */
  outdated: boolean;
  groups: number;
  extraBytes: number;
  /** Folders that are not connected, whose files are left out. */
  notConnected: number;
};

export type DuplicateGroup = {
  /** One of the files, which stands for the group. */
  fileId: number;
  name: string;
  extension: string;
  size: number;
  copies: number;
  extraBytes: number;
};

export type CopyRow = {
  id: number;
  name: string;
  displayFolder: string;
  modifiedMs: number | null;
  /** Another name of a file listed before it. */
  sameFile: boolean;
};

/** File sizes added up, not space on the disk. */
export type StorageSummary = {
  files: number;
  bytes: number;
  cloudBytes: number;
  byExtension: { extension: string; files: number; bytes: number }[];
  byFolder: { displayPath: string; loose: boolean; files: number; bytes: number }[];
  byDrive: { name: string; capacity: number | null; connected: boolean; files: number; bytes: number }[];
  byRoot: { rootId: number; bytes: number }[];
};

export type RebuildResult = {
  folders: number;
  foldersKept: boolean;
  rulesKept: boolean;
  settingsKept: boolean;
  /** Saved searches, tags and collections. */
  libraryKept: boolean;
};

export type PrivacyStatus = {
  indexPath: string;
  indexBytes: number;
  logPath: string;
  encrypted: boolean;
  networkFeatures: string[];
};

/** Holds only the settings the core supports. The interface hides every other one. */
export type Settings = Readonly<Record<string, string>>;

export type ErrorCode =
  | "NOT_FOUND"
  | "NOT_ALLOWED"
  | "PERMISSION_DENIED"
  | "UNAVAILABLE"
  | "ALREADY_RUNNING"
  | "INVALID_INPUT"
  | "NOT_OPENABLE"
  | "INDEX_DAMAGED"
  | "INDEX_TOO_NEW"
  | "INTERNAL";

export type AppError = { code: ErrorCode; message: string };

export type SortBy = "type" | "month";
export type LooseFolder = { id: number; displayPath: string; files: number };
export type PlanItem = {
  number: number;
  name: string;
  /** Inside the folder that is organised. */
  newFolder: string;
  newName: string;
  /** The name is taken there, so the file would get a new one. */
  renamed: boolean;
  /** Why it cannot be moved at all. */
  problem: string | null;
};
/** What would move where. Nothing has happened yet. */
export type MovePlan = { id: number; folder: string; by: SortBy; items: PlanItem[]; more: boolean };
export type Change = {
  id: number;
  by: SortBy;
  folder: string;
  createdMs: number;
  state: "moving" | "undoing" | "ended";
  /** In their new place now, so they can be moved back. */
  moved: number;
  kept: number;
  returned: number;
};
export type ChangeItem = {
  id: number;
  from: string;
  to: string;
  state: "waiting" | "moving" | "moved" | "kept" | "returning" | "returned";
  reason: string | null;
};

/** Sizes are in bytes. `null` always means that the system did not say. */
export type Hardware = {
  memory: number | null;
  memoryAvailable: number | null;
  processor: string | null;
  cores: number | null;
  threads: number | null;
  /** Empty when the system lists none. */
  graphics: { name: string | null; memory: number | null; status: "ready" | "disabled" | "not_working" | null }[] | null;
  /** The disk with the index. */
  disk: number | null;
  diskFree: number | null;
};
