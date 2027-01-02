import { ArrowLeft, HardDrive } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { SpaceItem, SpaceLevel, SpaceMap as Answer } from "../../bridge/types";
import { Button, Message, Panel, Segments } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

/** `skip`: how many of the largest are left out, which shows what was in "Everything else". */
type Place = { level: SpaceLevel; label: string; skip: number };

const STARTS = [
  ["types", "By type"],
  ["folders", "By folder"],
] as const;
const LOOKS = [
  ["map", "Map"],
  ["table", "Table"],
] as const;
const WIDTH = 220;

const oldShare = ({ bytes, oldBytes }: SpaceItem) => (bytes > 0 ? Math.floor((oldBytes / bytes) * 100) : 0);
/** Each box has a colour of its own, so that neighbours are told apart. What stands for the rest is grey. */
const tint = (item: SpaceItem, at: number) => (item.target.kind === "rest" ? "tint-rest" : `tint-${(at % 7) + 1}`);
const inWords = (item: SpaceItem) =>
  `${item.label}, ${formatSize(item.bytes)}, ${formatCount(item.files, "file")}, ${oldShare(item)}% not changed for a year`;

/** Boxes as large as what they stand for. The table says the same in numbers. */
export function SpaceMap() {
  const { store } = useApp();
  const [start, setStart] = useState<"types" | "folders">("types");
  const [look, setLook] = useState("map");
  const [inside, setInside] = useState<readonly Place[]>([]);
  const place = inside.at(-1);
  const level = place?.level ?? { kind: start };

  /** How many boxes of their own the level on screen has. */
  const [shown, setShown] = useState(0);
  const open = ({ target, label }: SpaceItem) => {
    if (target.kind === "file") void store.attempt(() => store.core.revealFile(target.value));
    else if (target.kind !== "rest") setInside([...inside, { level: target, label, skip: 0 }]);
    else {
      // The rest is the same level again, after the boxes that are already shown.
      const skip = (place?.skip ?? 0) + shown;
      setInside([...inside, { level, label, skip }]);
    }
  };
  const back = () => setInside(inside.slice(0, -1));

  return (
    <>
      <div className="spread">
        {place ? (
          <div className="archive-head">
            <Button look="icon" icon={ArrowLeft} aria-label="Back" onClick={back} />
            <h2 className="path">{inside.map(({ label }) => label).join(" › ")}</h2>
          </div>
        ) : (
          <Segments
            label="Start with"
            value={start}
            choices={STARTS}
            onChange={(next) => setStart(next as typeof start)}
          />
        )}
        <Segments label="Show as" value={look} choices={LOOKS} onChange={setLook} />
      </div>
      <Level
        key={JSON.stringify([level, place?.skip])}
        level={level}
        skip={place?.skip ?? 0}
        onShown={setShown}
        entered={inside.length > 0}
        table={look === "table"}
        onOpen={open}
        onBack={place && back}
      />
    </>
  );
}

type LevelProps = {
  level: SpaceLevel;
  skip: number;
  onShown(boxes: number): void;
  /** The box that was pressed is gone, so the first one here gets the focus. */
  entered: boolean;
  table: boolean;
  onOpen(item: SpaceItem): void;
  onBack: (() => void) | undefined;
};

function Level({ level, skip, onShown, entered, table, onOpen, onBack }: LevelProps) {
  // The level is the key of this component, so it never changes.
  const [fixed] = useState(level);
  const ask = useMemo(() => (core: Core) => core.getSpaceMap(fixed, skip), [fixed, skip]);
  const { answer, problem, retry } = useAnswer(ask);
  const boxes = answer?.items.filter(({ target }) => target.kind !== "rest").length ?? 0;
  useEffect(() => onShown(boxes), [boxes, onShown]);
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Adding up sizes…</p>;
  if (answer.items.length === 0) {
    return (
      <Panel>
        <Message icon={HardDrive} title="Nothing to add up here" text="Scan your folders to see what uses space." />
      </Panel>
    );
  }
  return (
    <>
      <p className="muted">
        {`${formatSize(answer.bytes)} in ${formatCount(answer.files, "file")}. Choose a type or folder to look inside, or a file to show it in its folder.`}
      </p>
      {table ? (
        <Table answer={answer} onOpen={onOpen} />
      ) : (
        <Boxes answer={answer} entered={entered} onOpen={onOpen} onBack={onBack} />
      )}
      <p className="small muted">Not changed for a year does not mean unused or safe to delete.</p>
    </>
  );
}

type BoxesProps = Pick<LevelProps, "entered" | "onOpen" | "onBack"> & {
  answer: Answer;
};

function Boxes({ answer, entered, onOpen, onBack }: BoxesProps) {
  const map = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(0);
  const items = answer.items.filter((item) => item.rect);
  const hasRest = answer.items.some(({ target }) => target.kind === "rest");
  const buttons = () => [...(map.current?.querySelectorAll("button") ?? [])];
  const last = items.length - 1;
  const current = Math.min(at, last);

  useEffect(() => {
    if (entered) map.current?.querySelector("button")?.focus();
  }, [entered]);

  function onKeyDown(event: KeyboardEvent) {
    const next = {
      ArrowRight: current + 1,
      ArrowDown: current + 1,
      ArrowLeft: current - 1,
      ArrowUp: current - 1,
      Home: 0,
      End: last,
    }[event.key];
    if (next !== undefined) buttons()[Math.max(0, Math.min(last, next))]?.focus();
    else if (event.key === "Backspace" && onBack) onBack();
    else return;
    event.preventDefault();
  }

  return (
    <>
      {/* The keys come from the buttons inside. */}
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/prefer-tag-over-role */}
      <div ref={map} className="map" role="group" aria-label="Space map, largest first" onKeyDown={onKeyDown}>
        {items.map((item, mine) => {
          const { target, label, rect } = item;
          if (!rect) return null;
          const style = {
            left: `${(rect.x / WIDTH) * 100}%`,
            top: `${rect.y}%`,
            width: `${(rect.width / WIDTH) * 100}%`,
            height: `${rect.height}%`,
          };
          const text = (
            <span className="map-text">
              <span className="cut">{label}</span>
              <span className="cut small">{formatSize(item.bytes)}</span>
            </span>
          );
          return (
            <button
              key={target.kind === "rest" ? "rest" : `${target.kind} ${target.value}`}
              type="button"
              className={tint(item, mine)}
              style={style}
              title={inWords(item)}
              aria-label={target.kind === "file" ? `Show in folder: ${inWords(item)}` : inWords(item)}
              tabIndex={mine === current ? 0 : -1}
              onFocus={() => setAt(mine)}
              onClick={() => onOpen(item)}
            >
              {text}
            </button>
          );
        })}
      </div>
      <p className="small muted">
        Small boxes are drawn larger than they are, so that they can be named. The sizes written are the true ones.
        {hasRest && " “Everything else” can be drawn smaller: choose it to see what is in it."}
      </p>
    </>
  );
}

function Table({ answer, onOpen }: { answer: Answer; onOpen(item: SpaceItem): void }) {
  return (
    <table className="list list-space">
      <thead>
        <tr>
          <th scope="col">Name</th>
          <th scope="col" className="end">
            Size
          </th>
          <th scope="col" className="end">
            Files
          </th>
          <th scope="col" className="end">
            Not changed for a year
          </th>
        </tr>
      </thead>
      <tbody>
        {answer.items.map((item) => (
          <tr key={JSON.stringify(item.target)}>
            <td>
              {/* The name inside is the label. */}
              {/* oxlint-disable-next-line jsx-a11y/control-has-associated-label */}
              <button
                type="button"
                className="cell-name"
                title={item.target.kind === "file" ? `Show ${item.label} in folder` : item.label}
                onClick={() => onOpen(item)}
              >
                <span className="cut">{item.label}</span>
              </button>
            </td>
            <td className="end">{formatSize(item.bytes)}</td>
            <td className="end">{formatCount(item.files, "file")}</td>
            <td className="end">{`${oldShare(item)}%`}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
