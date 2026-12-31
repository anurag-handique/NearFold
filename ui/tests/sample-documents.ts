import type { DocumentsCore, TableList } from "../src/bridge/documents";

/** The part of the made-up core that answers about single documents. */
export class SampleDocuments implements DocumentsCore {
  tables: TableList = {
    problem: null,
    complete: true,
    tables: [
      {
        number: 1,
        place: 'Sheet "Costs", A1:C3',
        rows: 3,
        columns: 3,
        start: [
          ["Region", "Quarter 1", "Quarter 2"],
          ["North", "4,12,000", "4,48,000"],
          ["South", "3,90,500", ""],
        ],
        merged: false,
        nested: false,
        uncalculated: 1,
        truncated: false,
      },
      {
        number: 2,
        place: 'Sheet "Rates", B2:C900',
        rows: 899,
        columns: 2,
        start: [
          ["Item", "Rate"],
          ["Print", "8,240"],
        ],
        merged: true,
        nested: false,
        uncalculated: 0,
        truncated: false,
      },
    ],
  };
  /** Numbers of the tables that were saved. */
  savedTables: number[] = [];
  listTables = async () => this.tables;
  exportTable = async (_: number, number: number) => {
    this.savedTables.push(number);
    return { guarded: number === 2 ? 1 : 0 };
  };
}
