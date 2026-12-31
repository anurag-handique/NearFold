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
};
export type TableList = {
  /** Why the tables could not be read: a fixed word such as "damaged". */
  problem: string | null;
  tables: TableView[];
  complete: boolean;
};

/** What the interface can ask about documents beyond their text. Part of `Core`. */
export type DocumentsCore = {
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
};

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
