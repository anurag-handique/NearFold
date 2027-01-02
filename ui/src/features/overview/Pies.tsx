import { useId } from "react";
import { useAppState } from "../../app/context";
import type { Core } from "../../bridge/core";
import { formatCount, formatNumber, formatSize } from "../../shared/format";
import { lastPart } from "../../shared/paths";
import { useAnswer } from "../use-answer";
import { percents } from "./Space";

const askDates = (core: Core) => core.getFileDates();
const askStorage = (core: Core) => core.getStorageSummary();
/** More folders than this are too many slices to tell apart. */
const FOLDERS_SHOWN = 4;

type Slice = { label: string; value: number; color: string; text: string };

/** What the bar above does not say: how old the files are, which folder is the large one, and what a search can read. */
export function Pies() {
  const { roots, texts } = useAppState();
  const dates = useAnswer(askDates, true).answer;
  const storage = useAnswer(askStorage, true).answer;

  const ages: Slice[] = dates
    ? (
        [
          ["Past 30 days", dates.ages.pastDays],
          ["1 to 12 months", dates.ages.pastYear],
          ["1 to 2 years", dates.ages.oneToTwoYears],
          ["2 to 5 years", dates.ages.twoToFiveYears],
          ["Older", dates.ages.older],
          ["Date unknown", dates.ages.notKnown],
        ] as const
      ).map(([label, value], at) => ({ label, value, color: at === 5 ? "var(--chart-rest)" : `var(--chart-${at + 1})`, text: formatCount(value, "file") }))
    : [];

  const sizes = roots
    .map((root) => ({ label: lastPart(root.displayPath), value: storage?.byRoot.find((each) => each.rootId === root.id)?.bytes ?? 0 }))
    .toSorted((a, b) => b.value - a.value);
  const rest = sizes.slice(FOLDERS_SHOWN).reduce((all, { value }) => all + value, 0);
  const folders: Slice[] = [
    ...sizes.slice(0, FOLDERS_SHOWN).map(({ label, value }, at) => ({ label, value, color: `var(--chart-${at + 1})`, text: formatSize(value) })),
    ...(rest > 0 ? [{ label: "Other folders", value: rest, color: "var(--chart-rest)", text: formatSize(rest) }] : []),
  ];

  const search: Slice[] = texts
    ? (
        [
          ["All of the text", texts.read - texts.partial, "var(--chart-2)"],
          ["Part of the text", texts.partial, "var(--chart-3)"],
          ["Could not be read", texts.problems, "var(--chart-7)"],
          // Every other file, so that the ring says how much of everything a search can look into.
          ["By name only", Math.max(0, (storage?.files ?? 0) - texts.read - texts.problems), "var(--chart-rest)"],
        ] as const
      ).map(([label, value, color]) => ({ label, value, color, text: formatCount(value, "file") }))
    : [];

  return (
    <div className="pies">
      <Pie title="Last changed" unit="files" slices={ages} />
      {/* One folder is a full circle, which says nothing. */}
      {roots.length > 1 && <Pie title="Size by folder" unit="folders" middle={formatNumber(roots.length)} slices={folders} />}
      <Pie title="Search inside" unit="files" slices={search} />
    </div>
  );
}

/** A ring with the total in the middle. The list beside it says everything the ring shows. */
function Pie({ title, unit, middle, slices }: { title: string; unit: string; middle?: string; slices: readonly Slice[] }) {
  const id = useId();
  const shown = slices.filter(({ value }) => value > 0);
  const whole = shown.reduce((all, { value }) => all + value, 0);
  if (whole === 0) return null;
  const shares = percents(shown.map(({ value }) => value));
  // A thin gap keeps two neighbours apart without their colours.
  const gap = shown.length > 1 ? 0.8 : 0;
  const lengths = shown.map(({ value }) => (value / whole) * 100);
  return (
    <section className="pie" aria-labelledby={id}>
      <svg viewBox="0 0 42 42" aria-hidden>
        {shown.map(({ label, color, text }, at) => {
          const length = lengths[at] ?? 0;
          const from = lengths.slice(0, at).reduce((all, each) => all + each, 0);
          return (
            <circle key={label} cx="21" cy="21" r="17" pathLength="100" style={{ stroke: color }} strokeDasharray={`${Math.max(0.4, length - gap)} 100`} strokeDashoffset={-from}>
              <title>{`${label}: ${text}`}</title>
            </circle>
          );
        })}
        <text className="pie-total" x="21" y="21">
          {middle ?? formatNumber(whole)}
        </text>
        <text className="pie-unit" x="21" y="26.5">
          {unit}
        </text>
      </svg>
      <div>
        <h2 id={id}>{title}</h2>
        <ul>
          {shown.map(({ label, color, text }, at) => (
            <li key={label} title={text}>
              <i style={{ background: color }} aria-hidden />
              <span>{label}</span>
              <b>{shares[at]}</b>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
