import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import type { Hardware } from "../../bridge/types";
import { Button, Panel } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";

const UNKNOWN = "Not known";

const joined = (...parts: (string | number | null)[]) => parts.filter(Boolean).join(", ") || UNKNOWN;

const STATUS = { ready: null, disabled: "switched off in Windows", not_working: "not working" } as const;

function graphics({ graphics: cards }: Hardware): string[] {
  if (cards === null) return [UNKNOWN];
  if (cards.length === 0) return ["None found"];
  return cards.map(({ name, memory, status }) =>
    // A chip that shares the main memory has little or none of its own.
    joined(name ?? "Unknown card", memory ? `${formatSize(memory)} of its own` : null, status && STATUS[status]),
  );
}

/** Asked again each time the page opens, because free memory and disk space change. */
export function ThisPc() {
  const { store } = useApp();
  const [pc, setPc] = useState<Hardware | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tries, setTries] = useState(0);
  useEffect(() => {
    let current = true;
    store.core.getHardware().then(
      (found) => {
        if (!current) return;
        setPc(found);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- "Try again" asks once more
  }, [store, tries]);
  return (
    <section className="group">
      <h2>This PC</h2>
      <Panel>
        {pc ? (
          <dl className="facts">
            <dt>Memory</dt>
            <dd>{joined(pc.memory && formatSize(pc.memory), pc.memoryAvailable && `${formatSize(pc.memoryAvailable)} free`)}</dd>
            <dt>Processor</dt>
            <dd>{joined(pc.processor, pc.cores && formatCount(pc.cores, "core"), pc.threads && formatCount(pc.threads, "thread"))}</dd>
            <dt>Graphics</dt>
            {graphics(pc).map((card, index) => (
              // oxlint-disable-next-line react/no-array-index-key -- two equal cards are possible, and the list never changes order
              <dd key={index}>{card}</dd>
            ))}
            <dt>Disk with the index</dt>
            <dd>{joined(pc.disk && formatSize(pc.disk), pc.diskFree === null ? null : `${formatSize(pc.diskFree)} free`)}</dd>
          </dl>
        ) : problem ? (
          <div className="facts-problem">
            <p>{problem}</p>
            <Button small onClick={() => setTries(tries + 1)}>
              Try again
            </Button>
          </div>
        ) : (
          <p className="facts-problem small muted">Looking at this PC…</p>
        )}
      </Panel>
      <p className="small muted">Only shown here. It is not saved or sent anywhere.</p>
    </section>
  );
}
