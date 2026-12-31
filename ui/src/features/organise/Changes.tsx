import { FolderTree, LoaderCircle, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useApp, useFormats } from "../../app/context";
import type { Change, ChangeItem } from "../../bridge/types";
import { Button, Line, Message, Panel } from "../../shared/controls";
import { capitalise, formatCount, formatWhen } from "../../shared/format";
import { useChanges } from "./use-changes";
import { SORTED, inStyle, moveReason } from "./words";

/** What Nearfold moved, with a way back. */
export function Changes() {
  const { store } = useApp();
  const formats = useFormats();
  const { changes, more } = useChanges();
  const [open, setOpen] = useState<number | null>(null);
  if (!changes) return null;
  if (changes.length === 0) {
    return (
      <Panel>
        <Message icon={FolderTree} title="Nothing moved yet" text="Files that Nearfold moves are listed here, with a way back." />
      </Panel>
    );
  }
  const busy = changes.some((change) => change.state !== "ended");
  return (
    <section aria-label="Moved files">
      <Panel>
        {changes.map((change) => (
          <div key={change.id}>
            <Line
              icon={change.state === "ended" ? (change.moved > 0 ? FolderTree : Undo2) : LoaderCircle}
              title={<span className="path">{`${SORTED[change.by]}: ${change.folder}`}</span>}
              detail={`${capitalise(formatWhen(change.createdMs, formats))}. ${outcome(change)}`}
            >
              <Button
                small
                aria-expanded={open === change.id}
                aria-label={`Files of ${change.folder}`}
                onClick={() => setOpen(open === change.id ? null : change.id)}
              >
                {open === change.id ? "Hide files" : "Show files"}
              </Button>
              {change.moved > 0 && (
                <Button
                  small
                  disabled={busy}
                  aria-label={`Undo in ${change.folder}`}
                  onClick={() => void store.undoChange(change.id)}
                >
                  Undo
                </Button>
              )}
            </Line>
            {open === change.id && <Items key={`${change.moved} ${change.returned}`} change={change} />}
          </div>
        ))}
        {more && (
          <div className="line">
            <Button small onClick={() => void more()}>
              Show older changes
            </Button>
          </div>
        )}
      </Panel>
    </section>
  );
}

function outcome({ state, moved, kept, returned }: Change): string {
  if (state === "moving") return "Moving now";
  if (state === "undoing") return "Moving back now";
  return [
    moved > 0 && `${formatCount(moved, "file")} moved`,
    returned > 0 && `${formatCount(returned, "file")} moved back`,
    kept > 0 && `${formatCount(kept, "file")} not moved`,
  ]
    .filter(Boolean)
    .join(", ");
}

const STATES: Record<ChangeItem["state"], string> = {
  waiting: "Waiting",
  moving: "Not clear; Undo looks for it again",
  moved: "Moved",
  kept: "Not moved",
  returning: "Not clear; Undo looks for it again",
  returned: "Moved back",
};

function Items({ change }: { change: Change }) {
  const { store } = useApp();
  const [items, setItems] = useState<readonly ChangeItem[]>([]);
  const [next, setNext] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const page = await store.core.listChangeItems(change.id);
      if (!current) return;
      setItems(page.items);
      setNext(page.nextCursor);
    });
    return () => {
      current = false;
    };
  }, [store, change.id]);
  const more = (cursor: string) =>
    store.attempt(async () => {
      const page = await store.core.listChangeItems(change.id, cursor);
      setItems((before) => [...before, ...page.items]);
      setNext(page.nextCursor);
    });
  return (
    <div className="change-items">
      <table className="skipped">
        <thead>
          <tr>
            <th scope="col">Before</th>
            <th scope="col">After</th>
            <th scope="col">Result</th>
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr key={item.id}>
              <td className="path">{inStyle(item.from, change.folder)}</td>
              <td className="path">{inStyle(item.to, change.folder)}</td>
              <td className="muted">
                {item.reason && item.state !== "returned"
                  ? `${item.state === "moved" ? "Not moved back" : STATES[item.state]}: ${moveReason(item.reason).toLowerCase()}`
                  : STATES[item.state]}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {next && (
        <Button small onClick={() => void more(next)}>
          Show more
        </Button>
      )}
    </div>
  );
}
