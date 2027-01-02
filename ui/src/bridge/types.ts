// The shapes the core sends and accepts. Kept in step with docs/CONTRACTS.md and crates/core/src/types.rs.

export type Page<T> = { items: T[]; nextCursor: string | null };

export type Root = {
  id: number;
  displayPath: string;
  status: "ready" | "scanning" | "paused" | "unavailable";
  lastScanMs: number | null;
  files: number;
  /** Scanned by itself when something in it changes. */
  watched: boolean;
};

/** What became of the folders that were picked together. A refused one comes with the reason, as text for the person. */
export type AddedRoots = { added: Root[]; refused: { name: string; message: string }[] };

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

/** A copy of the settings that was written on this PC. */
export type SettingsBackup = { atMs: number };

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
  held: "quietHours" | "fullScreen" | "lowBattery" | null;
  /** The schedule started it. */
  automatic: boolean;
};

/** Scans at set times. */
/** For all but the first three, the folder is scanned from time to time instead. */
export type WatchState = "watching" | "starting" | "paused" | "gone" | "notSupported" | "tooMany" | "failed";
export type AutomaticStatus = {
  /** Only the watched ones. */
  folders: { rootId: number; state: WatchState }[];
  paused: boolean;
  /** Null while paused means until the person ends it. */
  pausedUntilMs: number | null;
  scheduled: boolean;
  running: boolean;
  nextMs: number | null;
  /** Why a scan waits although it is time. */
  held: "paused" | "settling" | "battery" | "personActive" | "idleUnknown" | "retryLater" | null;
};

export type RecentFile = {
  file: FileRow;
  /** "opened" means from Neofile. */
  kind: "opened" | "added" | "changed";
  atMs: number;
};
export type RecentGroup = {
  period: "today" | "yesterday" | "pastWeek" | "earlier";
  files: RecentFile[];
  /** More files of one folder than are listed. */
  more: { displayFolder: string; files: number }[];
};
export type RecentFiles = {
  groups: RecentGroup[];
  often: RecentFile[];
  remembersOpened: boolean;
  /** Only the newest files were looked at, so the numbers can be too low. */
  cut: boolean;
};
/** A folder that recent files leaves out. */
export type PrivateFolder = { id: number; displayPath: string };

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
  /** Files of one group stand together. The order is the one inside each group. */
  group?: GroupBy;
  /** Only for names. */
  matchCase?: boolean;
  wholeWords?: boolean;
};
export type GroupBy = "none" | "type" | "date" | "folder";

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
  /** It was limited to a folder that is no longer in Neofile. */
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

export type CompareOptions = { ignoreSpace: boolean; ignoreCase: boolean; ignoreAttributeOrder: boolean };

export type Comparison = {
  left: FileRow;
  right: FileRow;
  changes: number;
  rows: CompareRow[];
  cut: boolean;
  partial: boolean;
  /** The index has no text for one of them, so nothing could be compared. */
  unread: boolean;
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
  /** Tables can be looked for in it. */
  tables: boolean;
  /** Music, a recording or a video, in which there may be speech. */
  recording: boolean;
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
  kind: "page" | "slide" | "slideNotes" | "sheet" | "row" | "section" | "note" | "lines" | "time";
  /** Counted from 1. For `time`, the seconds from the start of a recording. */
  number: number | null;
  label: string | null;
  /** From 0 to 100, for text read from a picture. */
  confidence: number | null;
  /** The full name of the document inside a ZIP file. */
  inside: string | null;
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
  /** The site a download comes from. Without one the file can only be added by hand. */
  site: string | null;
  /** Bytes of an earlier download that stopped before the end. */
  partial: number;
};

/** "waiting" is until another model has been checked. */
export type AddingModel = {
  id: string;
  name: string;
  file: string;
  stage: "downloading" | "copying" | "waiting" | "checking";
  done: number;
  total: number;
};

export type ModelProblem = { id: string; name: string; text: string };

export type AiStatus = {
  models: AiModel[];
  /** What is being downloaded or copied now, the oldest first. Several can run side by side. */
  adding: AddingModel[];
  /** Why models were not added. At most one for each, until it is tried again. */
  problems: ModelProblem[];
  /** Where Neofile keeps the models. */
  folder: string;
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
  /** About Neofile itself: a fixed text of the app, without sources. */
  about: boolean;
  /** Something to do and no question: a change of files, or one step with the chosen file. Nothing was looked up. */
  act: "change" | "open" | "show" | "summarise" | null;
  /** Plain text. The numbers are those of the sources, at least one each. */
  statements: { text: string; sources: number[] }[];
  sources: { number: number; passageId: number; file: FileRow; place: Place; quote: string }[];
  /** A fixed word for why there is no answer. */
  why: string | null;
  /** Where to look instead. */
  closest: { passageId: number; file: FileRow; place: Place; /** The document's own words, or empty. */ quote: string }[];
  /** Files that answer it by themselves, found without a model. */
  files: { file: FileRow; day: string | null; meaning: string | null; line: string }[];
  problem: string | null;
};

/** Work for the model that answers. It only reads and proposes; files change through a plan that the person approves. */
export type AiTask =
  | { kind: "suggest"; fileId: number }
  | { kind: "folders"; folderId: number; request: string; read: boolean }
  | { kind: "summariseFiles"; fileIds: number[] }
  | { kind: "summariseFolder"; folderId: number }
  | { kind: "explain"; folderId: number }
  | { kind: "request"; text: string; /** The chosen file, meant by “it”. */ aboutId?: number; /** What the person chose when several fitted. */ fileIds?: number[]; folderId?: number | null }
  | { kind: "rule"; text: string };
export type SuggestedFolder = { number: number; name: string; path: string; exists: boolean; files: number };
export type AiOutcome =
  | {
      kind: "suggestion";
      file: FileRow;
      category: string | null;
      tags: string[];
      name: string | null;
      /** How much of it was found in the text. Not a measured chance of being right. */
      confidence: "low" | "medium" | "high";
      reason: string;
    }
  | {
      kind: "folders";
      folders: SuggestedFolder[];
      plan: MovePlan;
      /** One for each item of the plan. */
      reasons: { matched: "word" | "category" | "type" | "date"; word: string | null; date: "text" | "lastChange" | null }[];
      left: { name: string; why: string }[];
      /** Documents that were read. The others were judged by name, type and date. */
      read: number;
      more: boolean;
    }
  | {
      kind: "summary";
      title: string;
      points: { text: string; source: number }[];
      sources: Question["sources"];
      /** Parts of the text that the model read, of all. */
      read: number;
      total: number;
      more: boolean;
      heldBack: number;
    }
  | { kind: "findFiles"; text: string }
  | { kind: "findText"; text: string }
  | { kind: "ask"; question: string }
  | {
      kind: "changes";
      plan: MovePlan;
      /** The folder that approval would make. */
      newFolder: string | null;
      /** Other files or programs may need one of these files where it is. */
      needed: boolean;
    }
  /** Several fit, and the person chooses. One of the lists is empty. */
  | { kind: "which"; files: FileRow[]; folders: { id: number; path: string }[]; more: boolean }
  | { kind: "rule"; rule: { choices: RuleChoices; text: string; doubts: string[] } }
  | { kind: "about"; text: string }
  | { kind: "nothing"; why: string };
export type AiWork = {
  id: number;
  state: "starting" | "working" | "done" | "failed";
  model: string;
  done: number;
  total: number;
  problem: string | null;
  result: AiOutcome | null;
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

/** By the day of their last change. */
export type FileDates = {
  /** The past 30 days, oldest first, each from midnight here. The last one is today. */
  days: { startMs: number; files: number }[];
  /** Each file is in one of these. `pastDays` is the same 30 days. `notKnown` has no date, or one still to come. */
  ages: { pastDays: number; pastYear: number; oneToTwoYears: number; twoToFiveYears: number; older: number; notKnown: number };
};

export type Category = "videos" | "images" | "audio" | "documents" | "archives" | "code" | "other";
/** What the space map shows. "folder" has the ID of a folder in the index. */
export type SpaceLevel =
  | { kind: "types" }
  | { kind: "folders" }
  | { kind: "folder"; value: number }
  | { kind: "type"; value: Category };
/** One box, the largest first. */
export type SpaceItem = {
  target:
    | { kind: "folder"; value: number }
    | { kind: "type"; value: Category }
    | { kind: "file"; value: number }
    /** Everything too small for a box of its own. */
    | { kind: "rest" };
  label: string;
  files: number;
  bytes: number;
  /** In files not changed for a year. */
  oldBytes: number;
  /** On a map of 220 by 100. Null when it takes no space. */
  rect: { x: number; y: number; width: number; height: number } | null;
};
export type SpaceMap = { files: number; bytes: number; items: SpaceItem[] };

/** Measured at the end of each scan. */
export type StorageHistory = {
  /** Oldest first, without the months in which nothing was scanned. `month` starts at 1. */
  months: {
    year: number;
    month: number;
    files: number;
    bytes: number;
    /** False when a folder was not scanned in that month, so the total leaves it out. */
    complete: boolean;
  }[];
  /** Folders measured at least twice. `files` and `bytes` are the change between the two times. */
  folders: {
    displayPath: string;
    fromMs: number;
    toMs: number;
    files: number;
    bytes: number;
    /** What changed the most, and by how much. */
    most: [Category, number] | null;
  }[];
};

export type SuggestionKind =
  | { kind: "downloads" }
  | { kind: "extraCopies" }
  | { kind: "archive" }
  | { kind: "backup"; folder: number };
/** Something to look at. Never a claim that a file can go. */
export type Suggestion = SuggestionKind & { title: string; reason: string; files: number; bytes: number };
export type SuggestionEntry = {
  /** A folder's for "archive", otherwise a file's. */
  id: number;
  name: string;
  displayFolder: string;
  files: number;
  bytes: number;
  modifiedMs: number | null;
};

export type ExportChoices = { files: boolean; text: boolean; activity: boolean; marks: boolean; settings: boolean };
export type ReportFormat = "word" | "markdown" | "pdf";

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

/** A conversation with the assistant that is kept for some days. */
export type KeptTalk = { id: number; at: number; turns: readonly (Question & { stopped?: boolean })[] };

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
  | "LOCKED"
  | "INTERNAL";

export type AppError = { code: ErrorCode; message: string };

export type SortBy = "type" | "month" | "rules" | "suggested";
export type LooseFolder = { id: number; displayPath: string; files: number };
export type PlanItem = {
  number: number;
  name: string;
  /** Where it is now, inside the folder that is organised. Empty for that folder itself. */
  folder: string;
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

/** A place where a file was, and where it may be now. */
export type FormerPlace = {
  name: string;
  displayFolder: string;
  /** The scan that noticed it. It happened some time before. */
  noticedMs: number;
  now: "moved" | "maybe" | "notListed";
  files: { file: FileRow; howSure: "followed" | "sameFile" | "sameContents" | "sameNameSizeAndDate" }[];
};

export type RuleAction =
  /** To a folder inside the same approved folder. May hold {year} and {month}. */
  | { kind: "move"; to: string }
  /** Without the type. Holds {name}. */
  | { kind: "rename"; name: string }
  | { kind: "tell" };
/** Empty lists are no condition. */
export type RuleChoices = {
  name: string;
  /** From `listRuleFolders`. 0 when a saved rule's folder is not listed now. */
  folder: number;
  below: boolean;
  changed: boolean;
  types: string[];
  nameWords: string[];
  textWords: string[];
  largerThan: number | null;
  smallerThan: number | null;
  action: RuleAction;
};
export type FileRule = {
  id: number;
  on: boolean;
  /** What it does, in a sentence made from the rule itself. */
  text: string;
  choices: RuleChoices;
  problems: string[];
  /** Names of rules that would send a file round and round together with this one. */
  circle: string[];
};
export type FileRules = { rules: FileRule[]; lost: number; roots: { id: number; displayPath: string }[] };
export type RuleFolder = { id: number; displayPath: string };
export type RuleMatch = {
  fileId: number;
  name: string;
  displayFolder: string;
  /** Null when it stays in its folder. */
  newFolder: string | null;
  newName: string | null;
  renamed: boolean;
  problem: string | null;
};
export type RulePreview = {
  id: number;
  text: string;
  /** The first ones. */
  files: RuleMatch[];
  matches: number;
  /** Files whose text was not read, so that they may match. */
  unknown: number;
  cancelled: boolean;
};
export type RuleSuggestions = {
  /** Approved with `approveMoves`. The number of an item is its place in `files`. */
  plan: MovePlan;
  files: { fileId: number; rule: string }[];
  told: { rule: string; file: FileRow }[];
  unknown: number;
  broken: string[];
};
