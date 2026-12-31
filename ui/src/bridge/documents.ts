import type { FileRow, Page } from "./types";

/** The start of one table. Everything in it is plain text from the document. */
export type TableView = {
  /** Counted from 1 in the file. */
  number: number;
  /** Such as `Sheet "Costs", A1:C9`. */
  place: string;
  rows: number;
  columns: number;
  start: string[][];
  merged: boolean;
  nested: boolean;
  /** Formulas without a saved result, which are blank here. */
  uncalculated: number;
  truncated: boolean;
  /** Why a table from a PDF may be wrong. */
  doubt: "gaps" | "uneven" | "letters" | null;
};
export type TableList = {
  /** Why the tables could not be read: a fixed word such as "damaged". */
  problem: string | null;
  tables: TableView[];
  complete: boolean;
};

/** What the interface can ask about documents beyond their text. Part of `Core`. */
export type DocumentsCore = KnowledgeCore & {
  /** Reads the file again, which can take some seconds. */
  listTables(fileId: number): Promise<TableList>;
  /** Rust opens the system's dialog. Null means cancelled. `guarded` cells would have run as a formula and got a mark. */
  exportTable(fileId: number, number: number): Promise<{ guarded: number } | null>;
  /**
   * Rust opens the system's folder picker. `chosen` holds paths as shown inside the ZIP; none means everything.
   * Null means cancelled. Writes nothing.
   */
  planExtract(fileId: number, chosen: string[]): Promise<ExtractPlan | null>;
  /** Writes what the plan says into the new folder. Never replaces a file. */
  approveExtract(planId: number): Promise<ExtractReport>;
  cancelExtract(): Promise<void>;
  /** Null when nothing is being extracted. */
  getExtractProgress(): Promise<{ bytes: number; total: number } | null>;
  revealExtracted(): Promise<void>;
  listVersions(cursor?: string): Promise<Page<VersionGroup>>;
  /** `apart` false takes it back. */
  setVersionsApart(fileId: number, others: number[], apart: boolean): Promise<void>;
};

export type VersionMember = {
  file: FileRow;
  /** What the name says, such as "v2" or "final". */
  marks: string[];
  with: number;
  /** Null when only the person's decision joined them. */
  percent: number | null;
  sameText: boolean;
  sameTitle: boolean;
  byPerson: boolean;
};
export type VersionNote =
  | { kind: "numberAndDate"; highest: number; newest: number }
  | { kind: "changedAfterFinal"; last: number; newer: number }
  | { kind: "severalFinal" };
export type VersionGroup = { members: VersionMember[]; more: number; notes: VersionNote[] };

export type SkippedItem = {
  name: string;
  /** A fixed word, such as "exists". */
  reason: string;
};
/** What extracting would do. Nothing has happened yet. */
export type ExtractPlan = {
  id: number;
  /** The new folder. */
  folder: string;
  files: number;
  size: number;
  skipped: SkippedItem[];
  skippedCount: number;
};
export type ExtractReport = {
  folder: string;
  files: number;
  failed: SkippedItem[];
  failedCount: number;
  /** Files that could not get the internet mark of the ZIP. */
  unmarked: number;
  /** Why it ended early: "cancelled", "disk_full" or another fixed word. */
  stopped: string | null;
};

/** A line of a document: the evidence for what is shown with it. */
export type Evidence = { file: FileRow; line: string };
export type EntityKind = "person" | "organisation" | "topic";
export type Entities = {
  items: { key: string; name: string; sure: boolean; files: number }[];
  total: number;
  cut: boolean;
};
export type TimelineList = {
  events: { evidence: Evidence; key: string; day: string; meaning: string | null; corrected: boolean }[];
  /** Dates with more than one reading or without a year. */
  open: { evidence: Evidence; key: string; readings: string[]; meaning: string | null }[];
  cut: boolean;
};
export type Deadlines = {
  due: { file: FileRow; key: string; day: string; daysLeft: number; line: string | null; corrected: boolean }[];
  upcoming: { evidence: Evidence; key: string; day: string | null; meaning: string | null; daysBefore: number | null }[];
  cut: boolean;
};
export type CheckItem = { words: string[]; count: number; mostMonths: number | null; mustBeValid: boolean };
export type CheckResult = {
  state: "present" | "missing" | "tooFew" | "old" | "ended" | "dateUnknown";
  months: number | null;
  ended: string | null;
  found: FileRow[];
  mentioned: FileRow[];
};
export type FactValue = { readings: string[]; line: string };
export type FileFacts = {
  dates: FactValue[];
  amounts: FactValue[];
  organisations: FactValue[];
  related: { file: FileRow; because: string[] }[];
};

/** What the graph can show in its middle. */
export type GraphPoint =
  | { kind: "file"; fileId: number }
  | { kind: "name"; of: EntityKind; key: string }
  | { kind: "date"; fileId: number; key: string }
  | { kind: "group"; groupId: number };
export type GraphNode = { point: GraphPoint; label: string; step: number };
/** `one` and `other` are places in `nodes`. Without evidence, the file is in the group. */
export type GraphEdge = { one: number; other: number; evidence: Evidence | null; sure: boolean };
export type GraphView = { nodes: GraphNode[]; edges: GraphEdge[]; cut: boolean };
export type CodeProject = {
  folderId: number;
  name: string;
  displayPath: string;
  madeFor: ("rust" | "node" | "python")[];
  files: number;
  codeFiles: number;
  configs: number;
  inside: number | null;
};
export type CodeMap = { projects: CodeProject[]; outlined: number; waiting: number; cut: boolean };
export type ConfigFile = { file: FileRow; what: string };
export type CodeHit = { file: FileRow; what: string; text: string; inside: string | null; line: number };
export type CodeSearch = "definitions" | "comments";

export type KnowledgeCore = {
  knowledgeGraph(middle: GraphPoint): Promise<GraphView>;
  codeMap(): Promise<CodeMap>;
  /** Of one project, by its folder, or of all. */
  codeConfigs(project: number | null): Promise<ConfigFile[]>;
  searchCode(text: string, what: CodeSearch, project: number | null, cursor: string | null): Promise<Page<CodeHit>>;
  knowledgeEntities(kind: EntityKind): Promise<Entities>;
  knowledgeEntity(kind: EntityKind, key: string): Promise<Evidence[]>;
  knowledgeTimeline(all: boolean): Promise<TimelineList>;
  knowledgeDeadlines(): Promise<Deadlines>;
  /** `day` null says that it is no date. `clear` takes the correction back. */
  correctDate(fileId: number, key: string, day: string | null, clear: boolean): Promise<void>;
  /** Null removes the reminder. */
  setReminder(fileId: number, key: string, daysBefore: number | null): Promise<void>;
  checkDocuments(items: CheckItem[]): Promise<CheckResult[]>;
  getFileFacts(fileId: number): Promise<FileFacts>;
};
