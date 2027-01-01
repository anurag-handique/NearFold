import { HardDrive } from "lucide-react";
import type { ReactNode } from "react";
import { useApp, useFormats } from "../../app/context";
import type { FileDates, StorageHistory, StorageSummary } from "../../bridge/types";
import { Button, Panel } from "../../shared/controls";
import { formatCount, formatDay, formatMonth, formatNumber, formatShortMonth, formatSize } from "../../shared/format";
import { byType } from "../storage/uses";
import { Columns, LineChart, Meters, Share, sizeTicks, ticks } from "./charts";
import { sum } from "./growth";

const MONTHS = 12;
const TYPES_SHOWN = 6;
/** Every tenth day, and today. */
const isLabelled = (index: number, last: number) => index === last || (index % 10 === 0 && last - index > 4);

type Asked<T> = { answer: T | null; problem: string | null; retry(): void };
type GraphProps<T> = { title: string; link: string; onLink(): void; asked: Asked<T>; about: string; children(answer: T): ReactNode };

/** A panel for one graph, also while its numbers are on their way or can't be read. */
function Graph<T>({ title, link, onLink, asked: { answer, problem, retry }, about, children }: GraphProps<T>) {
  return (
    <Panel
      title={title}
      action={
        <Button look="link" onClick={onLink}>
          {link}
        </Button>
      }
    >
      {answer ? (
        <>
          <p className="panel-text small muted">{about}</p>
          {children(answer)}
        </>
      ) : problem ? (
        <div className="panel-text buttons">
          <p className="muted">{problem}</p>
          <Button small aria-label={`Try again: ${title}`} onClick={retry}>
            Try again
          </Button>
        </div>
      ) : (
        <p className="panel-text buttons muted">Adding up…</p>
      )}
    </Panel>
  );
}

const count = (month: { year: number; month: number }) => month.year * 12 + month.month;

/** The past year of the history, if that is enough for a line. */
export function lineOf({ months: all }: StorageHistory): StorageHistory["months"] | null {
  const end = all.at(-1);
  const months = end ? all.filter((month) => count(month) > count(end) - MONTHS) : [];
  return months.length > 1 ? months : null;
}

export function SpaceOverTime(asked: Asked<StorageHistory>) {
  const { openStorage } = useApp();
  const formats = useFormats();
  return (
    <Graph
      title="Space used over time"
      link="Storage history"
      onLink={() => openStorage("history")}
      asked={asked}
      about="Measured at the end of each scan, past 12 months"
    >
      {(history) => {
        const end = history.months.at(-1);
        const months = lineOf(history);
        const first = months?.[0];
        if (!end || !first) {
          return (
            <p className="panel-text buttons muted">
              {end
                ? `${formatSize(end.bytes)} in ${formatMonth(end.year, end.month, formats)}. The graph starts once scans in two different months are done.`
                : "Nothing measured yet. The first measurement is taken at the end of the next scan."}
            </p>
          );
        }
        const long = count(end) - count(first);
        const partial = months.filter(({ complete }) => !complete).map(({ year, month }) => formatMonth(year, month, formats));
        return (
          <>
            <LineChart
              label="Space used over time"
              heads={["Month", "Space used"]}
              grid={sizeTicks(Math.max(...months.map(({ bytes }) => bytes)))}
              points={months.map((month) => ({
                key: count(month),
                at: (count(month) - count(first)) / long,
                value: month.bytes,
                tick: formatShortMonth(month.month, formats),
                name: formatMonth(month.year, month.month, formats),
                text: formatSize(month.bytes),
              }))}
            />
            {partial.length > 0 && (
              <p className="panel-text small muted plot-below">
                {`Not every folder was scanned in ${partial.join(", ")}, so the total there leaves some out.`}
              </p>
            )}
          </>
        );
      }}
    </Graph>
  );
}

export function Types(asked: Asked<StorageSummary>) {
  const { openStorage } = useApp();
  return (
    <Graph
      title="What uses space"
      link="Open Storage"
      onLink={() => openStorage("types")}
      asked={asked}
      about={`${formatSize(asked.answer?.bytes ?? 0)} in your folders`}
    >
      {(storage) => {
        const uses = byType(storage);
        const shown = uses.length > TYPES_SHOWN ? uses.slice(0, TYPES_SHOWN - 1) : uses;
        const rest = uses.slice(shown.length);
        const all = rest.length
          ? [...shown, { key: "rest", label: "Everything else", bytes: sum(rest.map(({ bytes }) => bytes)), files: sum(rest.map(({ files }) => files)) }]
          : shown;
        return (
          <Meters
            meters={all.map(({ key, label, bytes, files }) => ({ key, label, title: `${label}: ${formatCount(files, "file")}`, value: bytes, text: formatSize(bytes) }))}
          />
        );
      }}
    </Graph>
  );
}

export function Changes(asked: Asked<FileDates>) {
  const { openRecent } = useApp();
  const formats = useFormats();
  return (
    <Graph title="Files changed by day" link="Recent files" onLink={openRecent} asked={asked} about="By the day of their last change, past 30 days">
      {({ days }) =>
        days.every(({ files }) => files === 0) ? (
          <p className="panel-text buttons muted">No file was changed in the past 30 days.</p>
        ) : (
          <Columns
            label="Files changed by day"
            heads={["Day", "Files"]}
            grid={ticks(Math.max(3, ...days.map(({ files }) => files))).map((value) => ({ value, label: formatNumber(value) }))}
            points={days.map(({ startMs, files }, index) => ({
              key: startMs,
              at: (index + 0.5) / days.length,
              value: files,
              tick: isLabelled(index, days.length - 1) ? formatDay(startMs, formats) : undefined,
              name: formatDay(startMs, formats),
              text: formatNumber(files),
            }))}
          />
        )
      }
    </Graph>
  );
}

const AGES: readonly (readonly [keyof FileDates["ages"], string])[] = [
  ["pastDays", "Past 30 days"],
  ["pastYear", "1 to 12 months"],
  ["oneToTwoYears", "1 to 2 years"],
  ["twoToFiveYears", "2 to 5 years"],
  ["older", "Older"],
  ["notKnown", "Not known"],
];

export function Ages(asked: Asked<FileDates>) {
  const { openStorage } = useApp();
  return (
    <Graph title="Age of your files" link="Old files" onLink={() => openStorage("old")} asked={asked} about="Number of files by their last change">
      {({ ages }) => (
        <Meters
          meters={AGES.filter(([age]) => age !== "notKnown" || ages.notKnown > 0).map(([age, label]) => ({
            key: age,
            label,
            value: ages[age],
            text: formatNumber(ages[age]),
          }))}
        />
      )}
    </Graph>
  );
}

export function Drives(asked: Asked<StorageSummary>) {
  const { openStorage } = useApp();
  return (
    <Graph title="Drives" link="Space map" onLink={() => openStorage("map")} asked={asked} about="What your folders take of each drive">
      {({ byDrive }) => (
        <ul className="drives">
          {byDrive.map(({ name, capacity, connected, bytes }) => (
            <li key={name}>
              <div className="spread">
                <span className="with-icon">
                  <HardDrive className="icon" aria-hidden />
                  <span className="path">{name}</span>
                </span>
                <span className="small muted">
                  {formatSize(bytes)}
                  {capacity ? ` of ${formatSize(capacity)}` : connected && ", drive size not known"}
                  {!connected && ", not connected"}
                </span>
              </div>
              {capacity ? <Share share={bytes / capacity} /> : null}
            </li>
          ))}
        </ul>
      )}
    </Graph>
  );
}
