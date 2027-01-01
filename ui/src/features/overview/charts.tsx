import { useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";

/** Round numbers from 0 to at least `most`, three steps or fewer. */
export function ticks(most: number): number[] {
  const rough = Math.max(most / 3, 1e-9);
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((each) => each * power).find((each) => each >= rough * 0.999) ?? rough;
  return Array.from({ length: Math.ceil(most / step - 0.001) + 1 }, (_, at) => at * step);
}

const UNITS = ["bytes", "KB", "MB", "GB", "TB"];

/** The same for sizes, in one unit for the whole axis. */
export function sizeTicks(most: number): { value: number; label: string }[] {
  const unit = Math.min(UNITS.length - 1, Math.max(0, Math.floor(Math.log2(Math.max(most, 1)) / 10)));
  const one = 1024 ** unit;
  return ticks(most / one).map((value) => ({
    value: value * one,
    label: value === 0 ? "0" : `${Number(value.toPrecision(3))} ${UNITS[unit]}`,
  }));
}

export type Point = {
  key: string | number;
  /** From 0 at the start of the axis to 1 at its end. */
  at: number;
  value: number;
  /** Under the axis, where there is room for it. */
  tick?: string | undefined;
  /** In full, for the table and the note that follows the pointer. */
  name: string;
  text: string;
};

type PlotProps = {
  label: string;
  /** The heads of the two columns of the table. */
  heads: [string, string];
  points: readonly Point[];
  grid: readonly { value: number; label: string }[];
  /** How wide the part is that belongs to a point, from 0 to 1. */
  width: number;
  children: ReactNode;
};

const percent = (share: number) => `${share * 100}%`;
/** The labels of columns at the ends stay inside the plot. */
const edge = (at: number, width: number) => (at === 0 || at === 1 || (at > width + 1e-9 && at < 1 - width - 1e-9) ? undefined : at < 0.5 ? "first" : "last");
/** Where a point is, for the style sheet. */
const place = (at: number, height: number) => ({ "--at": at, "--height": height }) as CSSProperties;

/**
 * Axis, lines and the values one by one, with the pointer or the arrow keys. A table holds the same for a
 * screen reader. The text is ordinary text, so it keeps its size when the plot gets narrow.
 */
function Plot({ label, heads, points, grid, width, children }: PlotProps) {
  const [shown, setShown] = useState<number | null>(null);
  const top = grid.at(-1)?.value || 1;
  const point = shown === null ? undefined : points[shown];
  const last = points.length - 1;
  const onKeyDown = (event: KeyboardEvent) => {
    const now = shown ?? last;
    const next = { ArrowLeft: now - 1, ArrowRight: now + 1, Home: 0, End: last }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setShown(Math.min(last, Math.max(0, next)));
  };
  return (
    <>
      {/* oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the arrow keys read the values */}
      <div
        className="plot"
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- a <fieldset> is for a form
        role="group"
        aria-label={`${label}, chart. Arrow keys go from one value to the next.`}
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the arrow keys read the values
        tabIndex={0}
        onKeyDown={onKeyDown}
        onFocus={() => setShown((now) => now ?? last)}
        onBlur={() => setShown(null)}
        onPointerLeave={() => setShown(null)}
      >
        <div className="plot-labels" aria-hidden>
          {grid.map(({ value, label: text }) => (
            <span key={value} style={{ bottom: percent(value / top) }}>
              {text}
            </span>
          ))}
          {/* Takes the room that the longest one needs. */}
          <span className="plot-room">{grid.map(({ label: text }) => text).reduce((one, other) => (other.length > one.length ? other : one), "")}</span>
        </div>
        <div className="plot-area" aria-hidden>
          {grid.map(({ value }) => (
            <i key={value} className="plot-line" style={{ bottom: percent(value / top) }} />
          ))}
          {children}
          {points.map((each, index) => (
            <span
              key={each.key}
              className="plot-hit"
              style={{ left: percent(each.at - width / 2), width: percent(width) }}
              onPointerEnter={() => setShown(index)}
            />
          ))}
          {points.map(
            (each) =>
              each.tick && (
                <span key={each.key} className="plot-tick" data-end={edge(each.at, width / 2)} style={{ left: percent(edge(each.at, width / 2) ? Math.round(each.at) : each.at) }}>
                  {each.tick}
                </span>
              ),
          )}
        </div>
        <div className="plot-over" aria-live="polite">
          {point && (
            <span className="plot-note" data-side={point.at > 0.5 ? "left" : "right"} style={place(point.at, point.value / top)}>
              <strong>{point.text}</strong> <span className="muted">{point.name}</span>
            </span>
          )}
        </div>
      </div>
      <table className="hidden">
        <caption>{label}</caption>
        <thead>
          <tr>
            <th scope="col">{heads[0]}</th>
            <th scope="col">{heads[1]}</th>
          </tr>
        </thead>
        <tbody>
          {points.map((each) => (
            <tr key={each.key}>
              <th scope="row">{each.name}</th>
              <td>{each.text}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

type ChartProps = Omit<PlotProps, "children" | "width">;

/** A line over time, with its last value written beside it. */
export function LineChart(props: ChartProps) {
  const { points, grid } = props;
  const top = grid.at(-1)?.value || 1;
  const line = points.map(({ at, value }) => `${at * 100},${100 - (value / top) * 100}`).join(" ");
  const [first, last] = [points[0], points.at(-1)];
  if (!first || !last) return null;
  // Months without a scan leave gaps, so the nearest two say how much room each point has.
  const width = Math.min(1, ...points.slice(1).map(({ at }, index) => at - (points[index]?.at ?? 0)));
  return (
    <div className="plot-ends">
      <Plot {...props} width={width}>
        <svg viewBox="0 0 100 100" preserveAspectRatio="none">
          <polygon points={`${first.at * 100},100 ${line} ${last.at * 100},100`} />
          <polyline points={line} vectorEffect="non-scaling-stroke" />
        </svg>
        <span className="plot-dot" style={place(last.at, last.value / top)} />
        <strong className="plot-end" style={place(last.at, last.value / top)}>
          {last.text}
        </strong>
      </Plot>
    </div>
  );
}

/** One column for each point, with the highest value written above it. */
export function Columns(props: ChartProps) {
  const { points, grid } = props;
  const top = grid.at(-1)?.value || 1;
  const width = 1 / Math.max(1, points.length);
  const most = Math.max(0, ...points.map(({ value }) => value));
  const highest = most > 0 ? points.find(({ value }) => value === most) : undefined;
  return (
    <Plot {...props} width={width}>
      {points.map(
        ({ key, at, value }) =>
          value > 0 && <i key={key} className="plot-column" style={{ left: percent(at - width / 2), width: percent(width), height: percent(value / top) }} />,
      )}
      {highest && (
        <strong className="plot-peak" style={place(highest.at, most / top)}>
          {highest.text}
        </strong>
      )}
    </Plot>
  );
}

export type Meter = { key: string; label: string; title?: string | undefined; value: number; text: string };

/** A short list of amounts, each with a bar beside its number. */
export function Meters({ meters }: { meters: readonly Meter[] }) {
  const most = Math.max(1, ...meters.map(({ value }) => value));
  return (
    <ul className="bars meters">
      {meters.map(({ key, label, title, value, text }) => (
        <li key={key} title={title}>
          <span className="cut">{label}</span>
          <Share share={value / most} />
          <span className="end">{text}</span>
        </li>
      ))}
    </ul>
  );
}

/** How much of a whole. The numbers beside it say the same. */
export function Share({ share }: { share: number }) {
  return (
    <span className="bar share" aria-hidden>
      {share > 0 && <i style={{ width: percent(Math.min(1, share)) }} />}
    </span>
  );
}
