import { Table as TableIcon, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import type { TableList, TableView } from "../../bridge/documents";
import type { FileRow } from "../../bridge/types";
import { Button, Message, Select } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";
import { formatCount } from "../../shared/format";
import { skipReason } from "../scan-text";

const DOUBTS: Record<NonNullable<TableView["doubt"]>, string> = {
  gaps: "This table has no lines between its columns, so they were worked out from the gaps. Compare it with the PDF. The CSV file says this too.",
  uneven: "This table could not be read reliably: cells may be missing or in the wrong place. Compare it with the PDF. The CSV file says this too.",
  letters: "The PDF does not say what some letters of this table are. Compare it with the PDF. The CSV file says this too.",
};

/** The tables of one document, read again when this opens. */
export function Tables({ file, onClose }: { file: FileRow; onClose(): void }) {
  const { store } = useApp();
  const [found, setFound] = useState<TableList | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [chosen, setChosen] = useState(1);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let current = true;
    store.core.listTables(file.id).then(
      (answer) => current && setFound(answer),
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
  }, [store, file.id]);

  const table = found?.tables.find((each) => each.number === chosen);
  const refused = found?.problem ? skipReason(found.problem)[0] : null;
  const save = async (number: number) => {
    setSaving(true);
    await store.attempt(async () => {
      const saved = await store.core.exportTable(file.id, number);
      if (!saved) return;
      const marked = `${formatCount(saved.guarded, "cell")} started like a formula and got a ' in front, so that no program runs ${
        saved.guarded === 1 ? "it" : "them"
      }.`;
      store.notify("info", `The table was saved.${saved.guarded > 0 ? ` ${marked}` : ""}`);
    });
    setSaving(false);
  };
  return (
    <Dialog wide title={`Tables in ${file.name}`} onClose={onClose}>
      {problem || refused ? (
        <Message icon={TriangleAlert} tone="warning" title="The tables could not be read" text={problem ?? `${refused}.`} />
      ) : !found ? (
        <output className="muted">Looking for tables…</output>
      ) : !table ? (
        <Message
          icon={TableIcon}
          title="No tables found"
          text={`${found.complete ? "" : "Some pages are pictures or could not be read, and tables there are not found. "}Tables that are only a picture, or lines set apart with spaces, are not found.`}
        />
      ) : (
        <>
          {found.tables.length > 1 ? (
            <Select
              label="Table"
              value={String(chosen)}
              choices={found.tables.map((each) => [String(each.number), each.place] as const)}
              onChange={(value) => setChosen(Number(value))}
            />
          ) : (
            <p className="muted">{table.place}</p>
          )}
          <Cells table={table} />
          {table.doubt && (
            <p className="small with-icon">
              <TriangleAlert className="icon" aria-hidden />
              {DOUBTS[table.doubt]}
            </p>
          )}
          <p className="small muted">{`${notes(table)}${found.complete ? "" : " Some tables of this file may be missing."}`}</p>
        </>
      )}
      <div className="dialog-footer">
        <Button onClick={onClose}>Close</Button>
        {table && (
          <Button look="main" disabled={saving} onClick={() => void save(table.number)}>
            Export CSV
          </Button>
        )}
      </div>
    </Dialog>
  );
}

function Cells({ table }: { table: TableView }) {
  return (
    // Wide tables are moved with the arrow keys, which needs focus.
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
    <section className="table-cells" aria-label={table.place} tabIndex={0}>
      <table>
        <tbody>
          {table.start.map((row, at) => (
            // The rows never change places.
            // oxlint-disable-next-line react/no-array-index-key
            <tr key={at}>
              {row.map((cell, column) => (
                // oxlint-disable-next-line react/no-array-index-key
                <td key={column}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function notes({ rows, columns, start, merged, nested, uncalculated, truncated }: TableView): string {
  const part = rows > start.length || columns > (start[0]?.length ?? 0);
  return [
    `${formatCount(rows, "row")}, ${formatCount(columns, "column")}.`,
    part && "Only the start is shown here. The CSV file has all of it.",
    truncated && "The table is very large, so its end is missing, also in the CSV file.",
    merged && "Some cells are merged, so compare it with the original.",
    nested && "A cell held another table, which is now text in that cell.",
    uncalculated > 0 && `${formatCount(uncalculated, "formula")} had no saved result and ${uncalculated === 1 ? "is" : "are"} blank.`,
  ]
    .filter(Boolean)
    .join(" ");
}
