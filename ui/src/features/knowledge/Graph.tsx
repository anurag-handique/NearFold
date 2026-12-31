import { useCallback, useState } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { GraphNode, GraphPoint, GraphView } from "../../bridge/documents";
import { Button, Panel } from "../../shared/controls";
import { useAnswer } from "../use-answer";
import { dayText, Source } from "./shared";

const KIND = { file: "File", date: "Date", group: "Tag or collection" } as const;
const OF = { organisation: "Organisation", person: "Person", topic: "Topic" } as const;
const STARTS = 15;

type GraphProps = { middle: GraphPoint | null; onMiddle(middle: GraphPoint | null): void };

/** What is around one thing, as boxes and as a list. Every connection shows the line it comes from. */
export function Graph({ middle, onMiddle }: GraphProps) {
  return middle ? <Around key={JSON.stringify(middle)} middle={middle} onMiddle={onMiddle} /> : <Starts onMiddle={onMiddle} />;
}

const askStarts = async (core: Core) => {
  const [organisations, people, groups] = await Promise.all([
    core.knowledgeEntities("organisation"),
    core.knowledgeEntities("person"),
    core.listGroups(),
  ]);
  return { organisations, people, groups };
};

function Starts({ onMiddle }: { onMiddle(middle: GraphPoint): void }) {
  const { answer, problem } = useAnswer(askStarts);
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Reading your documents’ text…</p>;
  const starts: { label: string; point: GraphPoint }[] = [
    ...answer.groups.filter((group) => group.files > 0 && group.id > 0).map(({ name, id }) => ({ label: name, point: { kind: "group", groupId: id } as const })),
    ...answer.organisations.items.map(({ name, key }) => ({ label: name, point: { kind: "name", of: "organisation", key } as const })),
    ...answer.people.items.map(({ name, key }) => ({ label: name, point: { kind: "name", of: "person", key } as const })),
  ];
  if (starts.length === 0) return <p>There is nothing to connect yet. Give files a tag, or let Nearfold read documents that name organisations or people.</p>;
  return (
    <Panel title="Start with">
      <ul className="knowledge-list">
        {starts.slice(0, STARTS).map(({ label, point }) => (
          <li key={JSON.stringify(point)}>
            <Button look="link" onClick={() => onMiddle(point)}>
              {label}
            </Button>
            <span className="muted small">{` ${kindOf(point)}`}</span>
          </li>
        ))}
      </ul>
      <p className="small muted">You can also start from any name under People and organisations, or from a file’s names and dates.</p>
    </Panel>
  );
}

const kindOf = (point: GraphPoint) => (point.kind === "name" ? OF[point.of] : KIND[point.kind]);

function labelOf({ point, label }: GraphNode): string {
  if (point.kind !== "date") return label;
  const [, days = "", meaning = ""] = /^([-\d]+(?: \/ [-\d]+)*)(.*)$/.exec(label) ?? [];
  return days ? `${days.split(" / ").map(dayText).join(" or ")}${meaning}` : label;
}

/** In percent of the drawing: the middle, a ring around it for each step, and never two boxes on one spot. */
function places({ nodes }: GraphView) {
  const rings = [0, 1, 2].map((step) => nodes.flatMap((node, at) => (node.step === step ? [at] : [])));
  return nodes.map(({ step }, at) => {
    const ring = rings[step] ?? [];
    if (step === 0 || ring.length === 0) return { x: 50, y: 50 };
    const turn = ((ring.indexOf(at) + (step === 2 ? 0.5 : 0)) / ring.length) * 2 * Math.PI - Math.PI / 2;
    const [wide, high] = step === 1 && (rings[2] ?? []).length > 0 ? [24, 24] : [41, 43];
    return { x: 50 + wide * Math.cos(turn), y: 50 + high * Math.sin(turn) };
  });
}

function Around({ middle, onMiddle }: { middle: GraphPoint; onMiddle(middle: GraphPoint | null): void }) {
  const { store } = useApp();
  const ask = useCallback((core: Core) => core.knowledgeGraph(middle), [middle]);
  const { answer, problem } = useAnswer(ask);
  const [chosen, setChosen] = useState(0);
  const back = (
    <Button small onClick={() => onMiddle(null)}>
      Start with something else
    </Button>
  );
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Reading your documents’ text…</p>;
  const node = answer.nodes[chosen] ?? answer.nodes[0];
  if (!node) {
    return (
      <>
        <p>Nothing is connected to this, or it is no longer there.</p>
        <div>{back}</div>
      </>
    );
  }
  const at = answer.nodes.indexOf(node);
  const where = places(answer);
  const edges = answer.edges.filter((edge) => edge.one === at || edge.other === at);
  const { point } = node;
  return (
    <>
      <div>{back}</div>
      <div className="knowledge-columns graph-columns">
        <section className="graph" aria-label="Connections">
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            {answer.edges.map((edge) => {
              const [one, other] = [where[edge.one], where[edge.other]];
              if (!one || !other) return null;
              return (
                <line
                  key={`${edge.one} ${edge.other}`}
                  className={edges.includes(edge) ? "graph-near" : undefined}
                  strokeDasharray={edge.sure ? undefined : "4 3"}
                  x1={one.x}
                  y1={one.y}
                  x2={other.x}
                  y2={other.y}
                />
              );
            })}
          </svg>
          {answer.nodes.map((each, index) => (
            <button
              key={JSON.stringify(each.point)}
              type="button"
              className="graph-node"
              aria-pressed={index === at}
              title={labelOf(each)}
              style={{ left: `${where[index]?.x}%`, top: `${where[index]?.y}%` }}
              onClick={() => setChosen(index)}
            >
              <span className="cut">{labelOf(each)}</span>
            </button>
          ))}
        </section>
        <Panel title={`Why connected: ${labelOf(node)}`}>
          <p className="small muted">{kindOf(point)}</p>
          <div className="buttons">
            {at !== 0 && (
              <Button small onClick={() => onMiddle(point)}>
                Put in the middle
              </Button>
            )}
            {point.kind === "file" && (
              <Button small onClick={() => void store.attempt(() => store.core.revealFile(point.fileId))}>
                Show in folder
              </Button>
            )}
          </div>
          <ul className="knowledge-list">
            {edges.map((edge) => {
              const other = answer.nodes[edge.one === at ? edge.other : edge.one];
              return (
                other && (
                  <li key={`${edge.one} ${edge.other}`} className="graph-reason">
                    <strong>{labelOf(other)}</strong>
                    {edge.evidence ? (
                      <Source file={edge.evidence.file} line={edge.evidence.line} />
                    ) : (
                      <p className="small muted">The file has this tag or is in this collection.</p>
                    )}
                    {!edge.sure && <p className="small muted">Not sure: the rules can mistake this.</p>}
                  </li>
                )
              );
            })}
          </ul>
        </Panel>
      </div>
      {answer.cut && <p className="small muted">There is more than fits here. Put another box in the middle to see what is around it.</p>}
    </>
  );
}
