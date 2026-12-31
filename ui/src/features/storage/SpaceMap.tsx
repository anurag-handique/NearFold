import { ArrowLeft, HardDrive } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { SpaceItem, SpaceLevel, SpaceMap as Answer } from "../../bridge/types";
import { Button, Message, Panel, Segments } from "../../shared/controls";
import { formatCount, formatSize } from "../../shared/format";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

type Place = { level: SpaceLevel; label: string };

const STARTS = [
  ["types", "By type"],
  ["folders", "By folder"],
] as const;
const LOOKS = [
  ["map", "Map"],
  ["table", "Table"],
] as const;
const WIDTH = 220;
const HEAT = ["Under 25%", "25% to 50%", "50% to 75%", "75% or more"];

const oldShare = ({ bytes, oldBytes }: SpaceItem) => (bytes > 0 ? Math.floor((oldBytes / bytes) * 100) : 0);
const heat = (item: SpaceItem) => `heat-${Math.min(3, Math.floor(oldShare(item) / 25))}`;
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

  const open = ({ target, label }: SpaceItem) => {
    if (target.kind === "file") void store.attempt(() => store.core.revealFile(target.value));
    else if (target.kind !== "rest") setInside([...inside, { level: target, label }]);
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
        key={JSON.stringify(level)}
        level={level}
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
  /** The box that was pressed is gone, so the first one here gets the focus. */
  entered: boolean;
  table: boolean;
  onOpen(item: SpaceItem): void;
  onBack: (() => void) | undefined;
};

function Level({ level, entered, table, onOpen, onBack }: LevelProps) {
  // The level is the key of this component, so it never changes.
  const [fixed] = useState(level);
  const ask = useMemo(() => (core: Core) => core.getSpaceMap(fixed), [fixed]);
  const { answer, problem, retry } = useAnswer(ask);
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

type BoxesProps = Pick<LevelProps, "entered" | "onOpen" | "onBack"> & { answer: Answer };

function Boxes({ answer, entered, onOpen, onBack }: BoxesProps) {
  const map = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(0);
  // What stands for the rest is always the last one, so the buttons have the numbers from 0 to `last`.
  const items = answer.items.filter((item) => item.rect);
  const buttons = () => [...(map.current?.querySelectorAll("button") ?? [])];
  const last = items.filter(({ target }) => target.kind !== "rest").length - 1;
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
          if (target.kind === "rest") {
            return (
              <div key="rest" className={heat(item)} style={style} title={inWords(item)}>
                {text}
              </div>
            );
          }
          return (
            <button
              key={`${target.kind} ${target.value}`}
              type="button"
              className={heat(item)}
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
      <p className="legend small muted">
        Not changed for a year:
        {HEAT.map((words, index) => (
          <span key={words}>
            <i className={`heat-${index}`} aria-hidden />
            {words}
          </span>
        ))}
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
              {item.target.kind === "rest" ? (
                <span className="cell-name">{item.label}</span>
              ) : (
                <button
                  type="button"
                  className="cell-name"
                  title={item.target.kind === "file" ? `Show ${item.label} in folder` : item.label}
                  onClick={() => onOpen(item)}
                >
                  <span className="cut">{item.label}</span>
                </button>
              )}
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
