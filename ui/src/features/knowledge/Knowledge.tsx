import { FileText } from "lucide-react";
import { useState } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { GraphPoint } from "../../bridge/documents";
import { Button, Message, Panel, Segments } from "../../shared/controls";
import { Code } from "./Code";
import { Checks } from "./Checks";
import { Reminders, Timeline } from "./Dates";
import { Graph } from "./Graph";
import { Names } from "./Names";
import "./knowledge.css";

const VIEWS = [
  ["names", "People and organisations"],
  ["graph", "Graph"],
  ["timeline", "Timeline"],
  ["reminders", "Reminders"],
  ["checks", "Health checks"],
  ["code", "Code"],
] as const;

type View = (typeof VIEWS)[number][0];

type KnowledgeProps = { /** Starts with the coming dates. */ reminders: boolean; middle: GraphPoint | null; onMiddle(middle: GraphPoint | null): void };

/** What the documents say, always with the line it comes from. */
export function Knowledge({ reminders, middle, onMiddle }: KnowledgeProps) {
  const { store } = useApp();
  const { texts } = useAppState();
  const on = useSetting("search.contents").value === "on";
  const [view, setView] = useState<View>(reminders ? "reminders" : middle ? "graph" : "names");
  return (
    <div className="page knowledge">
      <div className="spread storage-head">
        <h1>Knowledge</h1>
        {texts && on && <Segments label="Knowledge view" value={view} choices={VIEWS} onChange={(next) => setView(next as View)} />}
      </div>
      {!texts || !on ? (
        <Panel>
          <Message icon={FileText} title="Find names and dates" text="Nearfold has to read your documents first. A copy of the text is kept in the index on this PC.">
            {texts && (
              <Button look="main" onClick={() => void store.setContents(true)}>
                Read my documents
              </Button>
            )}
          </Message>
        </Panel>
      ) : (
        <>
          {view === "names" && (
            <Names
              onGraph={(next) => {
                onMiddle(next);
                setView("graph");
              }}
            />
          )}
          {view === "graph" && <Graph middle={middle} onMiddle={onMiddle} />}
          {view === "timeline" && <Timeline />}
          {view === "reminders" && <Reminders />}
          {view === "checks" && <Checks />}
          {view === "code" && <Code />}
        </>
      )}
    </div>
  );
}
