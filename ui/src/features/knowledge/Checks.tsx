import { useRef, useState } from "react";
import { useApp } from "../../app/context";
import type { CheckItem, CheckResult } from "../../bridge/documents";
import { Button, Panel } from "../../shared/controls";
import { dayText, Source } from "./shared";

type Line = { id: number; words: string; count: string; months: string; valid: boolean };

function said(result: CheckResult): string {
  switch (result.state) {
    case "present":
      return "Files with these words are there";
    case "missing":
      return "No file found. It may have another name";
    case "tooFew":
      return "Fewer files than wanted";
    case "old":
      return `The newest is ${result.months ?? 0} months old`;
    case "ended":
      return result.ended ? `Ended on ${dayText(result.ended)}` : "Ended";
    default:
      return "The age or last day could not be found";
  }
}

/** A set of documents against the person's own list. The list is not saved. */
export function Checks() {
  const { store } = useApp();
  const next = useRef(1);
  const blank = (): Line => ({ id: next.current++, words: "", count: "1", months: "", valid: false });
  const [lines, setLines] = useState<Line[]>(() => [{ id: 0, words: "", count: "1", months: "", valid: false }]);
  const [results, setResults] = useState<{ words: string; result: CheckResult }[] | null>(null);
  const [busy, setBusy] = useState(false);
  const wanted = lines.filter((line) => line.words.trim());
  const set = (id: number, change: Partial<Line>) => setLines(lines.map((line) => (line.id === id ? { ...line, ...change } : line)));
  const run = async () => {
    const items: CheckItem[] = wanted.map((line) => ({
      words: line.words.split(",").map((word) => word.trim()).filter(Boolean),
      count: Math.min(Number(line.count) || 1, 100),
      mostMonths: line.months ? Math.min(Number(line.months), 1200) : null,
      mustBeValid: line.valid,
    }));
    setBusy(true);
    await store.attempt(async () => {
      const found = await store.core.checkDocuments(items);
      setResults(found.map((result, at) => ({ words: wanted[at]?.words ?? "", result })));
    });
    setBusy(false);
  };
  return (
    <>
      <p>These are checks to help you, not legal or financial advice.</p>
      <p className="muted small">
        Write what you need, one line each, such as “bank statement” or “passport”. Words separated by commas are other names for the same thing. All read documents are looked at.
      </p>
      {lines.map((line, at) => (
        <div key={line.id} className="knowledge-check">
          <input aria-label={`Document ${at + 1}`} placeholder="Words that name it" value={line.words} onChange={(event) => set(line.id, { words: event.target.value })} />
          <label>
            Files <input type="number" min={1} max={100} value={line.count} onChange={(event) => set(line.id, { count: event.target.value })} />
          </label>
          <label>
            Not older than <input type="number" min={1} max={1200} value={line.months} onChange={(event) => set(line.id, { months: event.target.value })} /> months
          </label>
          <label>
            <input type="checkbox" checked={line.valid} onChange={(event) => set(line.id, { valid: event.target.checked })} /> Must still be valid
          </label>
        </div>
      ))}
      <div className="buttons">
        <Button disabled={lines.length >= 50} onClick={() => setLines([...lines, blank()])}>
          Add a line
        </Button>
        <Button look="main" busy={busy} disabled={busy || wanted.length === 0} onClick={() => void run()}>
          Check
        </Button>
      </div>
      {results?.map(({ words, result }) => (
        <Panel key={words} title={words}>
          <p>{said(result)}</p>
          {result.found.map((file) => (
            <Source key={file.id} file={file} line={null} />
          ))}
          {result.mentioned.length > 0 && (
            <>
              <p className="small muted">Only mentioned in:</p>
              {result.mentioned.map((file) => (
                <Source key={file.id} file={file} line={null} />
              ))}
            </>
          )}
        </Panel>
      ))}
    </>
  );
}
