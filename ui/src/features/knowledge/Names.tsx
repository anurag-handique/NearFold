import { useCallback, useState } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { EntityKind, Evidence, GraphPoint } from "../../bridge/documents";
import { Button, Panel, Segments } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { useAnswer } from "../use-answer";
import { Source } from "./shared";

const KINDS = [
  ["organisation", "Organisations"],
  ["person", "People"],
  ["topic", "Topics"],
] as const;

export function Names({ onGraph }: { onGraph(middle: GraphPoint): void }) {
  const [kind, setKind] = useState<EntityKind>("organisation");
  return (
    <>
      <Segments label="Kind of name" value={kind} choices={KINDS} onChange={(next) => setKind(next as EntityKind)} />
      <p className="muted small">
        Found by fixed rules, so some are missed or wrong. People are only found after a title such as “Mr.” or a label such as “Tenant:”.
      </p>
      <OneKind key={kind} kind={kind} onGraph={onGraph} />
    </>
  );
}

function OneKind({ kind, onGraph }: { kind: EntityKind; onGraph(middle: GraphPoint): void }) {
  const { store } = useApp();
  const ask = useCallback((core: Core) => core.knowledgeEntities(kind), [kind]);
  const { answer, problem } = useAnswer(ask);
  const [open, setOpen] = useState<{ key: string; name: string; found: Evidence[] } | null>(null);
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Reading your documents’ text…</p>;
  if (answer.items.length === 0) return <p>None found.</p>;
  const show = (key: string, name: string) =>
    store.attempt(async () => setOpen({ key, name, found: await store.core.knowledgeEntity(kind, key) }));
  return (
    <div className="knowledge-columns">
      <Panel title={`${formatCount(answer.total, "name")}`}>
        <ul className="knowledge-list">
          {answer.items.map((entity) => (
            <li key={entity.key}>
              <Button look="link" onClick={() => void show(entity.key, entity.name)}>
                {entity.name}
              </Button>
              <span className="muted small">{` ${formatCount(entity.files, "file")}${entity.sure ? "" : ", not sure"}`}</span>
            </li>
          ))}
        </ul>
        {answer.total > answer.items.length && <p className="small muted">Only the first are listed.</p>}
      </Panel>
      {open && (
        <Panel title={`Where “${open.name}” is named`}>
          <Button small onClick={() => onGraph({ kind: "name", of: kind, key: open.key })}>
            Show in the graph
          </Button>
          {open.found.map((each) => (
            <Source key={each.file.id} file={each.file} line={each.line} />
          ))}
        </Panel>
      )}
    </div>
  );
}
