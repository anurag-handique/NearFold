import { ArrowLeft, CopyCheck } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Core } from "../../bridge/core";
import type { CompareRow, CompareSide, FileRow } from "../../bridge/types";
import { Button, Message, Panel } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { MarkedText } from "../files/MarkedText";
import { placeName } from "../files/places";
import { useFileActions } from "../files/use-file-actions";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

export type Pair = { left: number; right: number };

/** Two documents side by side, with only their differences and a little around each. */
export function Compare({ pair, onClose }: { pair: Pair; onClose(): void }) {
  const ask = useCallback((core: Core) => core.compareFiles(pair.left, pair.right), [pair]);
  const { answer, problem, retry } = useAnswer(ask);
  const [at, setAt] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);
  const table = useRef<HTMLTableElement>(null);
  useEffect(() => heading.current?.focus(), []);

  const last = answer?.rows.findLast((row) => row.change !== null)?.change ?? 0;
  const goTo = (change: number) => {
    setAt(change);
    const row = table.current?.querySelector<HTMLElement>(`[data-change="${change}"]`);
    row?.scrollIntoView({ block: "center" });
    row?.focus({ preventScroll: true });
  };
  return (
    <div className="page">
      <div className="spread">
        <div className="archive-head">
          <Button look="icon" icon={ArrowLeft} aria-label="Back to similar documents" onClick={onClose} />
          <div>
            <h1 ref={heading} tabIndex={-1}>
              Compare documents
            </h1>
            {answer && (
              <p className="muted">
                {`${answer.changes === 0 ? "No changes" : formatCount(answer.changes, "change")} found. Text only; layout and pictures are not compared.`}
                {answer.partial && " Some of the text could not be read, so there may be more."}
                {answer.cut && " Only the first part is shown."}
              </p>
            )}
          </div>
        </div>
        {last > 1 && (
          <div className="buttons">
            <Button disabled={at <= 1} onClick={() => goTo(at - 1)}>
              Previous change
            </Button>
            <Button disabled={at >= last} onClick={() => goTo(at + 1)}>
              Next change
            </Button>
          </div>
        )}
      </div>
      {problem ? (
        <Unreadable problem={problem} onRetry={retry} />
      ) : !answer ? (
        <p className="muted">Comparing the text…</p>
      ) : (
        <Panel>
          <table ref={table} className="compare">
            <thead>
              <tr>
                <Head file={answer.left} />
                <Head file={answer.right} />
              </tr>
            </thead>
            <tbody>
              {answer.rows.map((row, index, rows) => (
                <Row
                  // The list never changes order.
                  // oxlint-disable-next-line react/no-array-index-key
                  key={index}
                  row={row}
                  first={row.change !== null && rows[index - 1]?.change !== row.change}
                  left={answer.left}
                  right={answer.right}
                />
              ))}
            </tbody>
          </table>
          {answer.changes === 0 && (
            <Message icon={CopyCheck} title="The text is the same" text="The files can still differ in layout, pictures or details such as the author." />
          )}
        </Panel>
      )}
    </div>
  );
}

function Head({ file }: { file: FileRow }) {
  const actions = useFileActions();
  return (
    <th scope="col">
      <span className="path">{file.name}</span>
      <span className="small muted path">{file.displayFolder}</span>
      <Button look="link" aria-label={`Show ${file.name} in folder`} disabled={file.missing} onClick={() => void actions.reveal(file)}>
        Show in folder
      </Button>
    </th>
  );
}

type RowProps = { row: CompareRow; first: boolean; left: FileRow; right: FileRow };

function Row({ row, first, left, right }: RowProps) {
  if (row.skipped > 0) {
    return (
      <tr>
        <td colSpan={2} className="compare-gap small muted">
          {`${formatCount(row.skipped, "part")} the same`}
        </td>
      </tr>
    );
  }
  const changed = row.change !== null;
  return (
    <tr data-change={first ? row.change : undefined} tabIndex={first ? -1 : undefined}>
      <Side side={row.left} file={left} change={changed ? "removed" : null} />
      <Side side={row.right} file={right} change={changed ? "added" : null} />
    </tr>
  );
}

function Side({ side, file, change }: { side: CompareSide | null; file: FileRow; change: "removed" | "added" | null }) {
  const actions = useFileActions();
  if (!side) {
    return (
      <td>
        <span className="hidden">Not in this file</span>
      </td>
    );
  }
  if (!change) {
    return (
      <td>
        <MarkedText parts={side.text} />
      </td>
    );
  }
  const place = placeName(side.place);
  return (
    <td className={`compare-${change}`}>
      <span aria-hidden>{change === "removed" ? "\u2212 " : "+ "}</span>
      <MarkedText parts={side.text} />
      <Button
        look="link"
        className="compare-place"
        title={`Open ${file.name}`}
        aria-label={`${place}: open ${file.name}`}
        disabled={file.missing || file.cloudOnly}
        onClick={() => void actions.open(file)}
      >
        {place}
      </Button>
    </td>
  );
}
