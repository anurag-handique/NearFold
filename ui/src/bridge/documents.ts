import { invoke } from "@tauri-apps/api/core";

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
};

export const documentsCore: DocumentsCore = {
  listTables: (fileId) => invoke("list_tables", { fileId }),
  exportTable: (fileId, number) => invoke("export_table", { fileId, number }),
};
