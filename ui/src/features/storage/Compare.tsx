import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowLeft, ChevronDown, ChevronUp, CopyCheck, FileWarning, UnfoldVertical } from "lucide-react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Core } from "../../bridge/core";
import type { CompareOptions, CompareRow, CompareSide, FileRow } from "../../bridge/types";
import { useFormats } from "../../app/context";
import { Button, Message, Panel } from "../../shared/controls";
import { formatCount, formatSize, formatWhen } from "../../shared/format";
import { MarkedText } from "../files/MarkedText";
import { placeName } from "../files/places";
import { useFileActions } from "../files/use-file-actions";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

export type Pair = { left: number; right: number };

/** Unchanged lines that stay in view before and after each change. */
export const CONTEXT = 3;
/** From this many rows on, only those near the window are drawn. */
const MANY = 500;
const ROW_HEIGHT = 26;
const MARKUP = new Set(["html", "htm", "jsx", "tsx", "vue", "svelte", "xml", "svg"]);
const NOTHING_IGNORED: CompareOptions = { ignoreSpace: false, ignoreCase: false, ignoreAttributeOrder: false };

/** The second sentence of the note: only what is being ignored. */
function ignoring(options: CompareOptions): string {
  const names = [
    options.ignoreSpace && "spacing",
    options.ignoreCase && "letter case",
    options.ignoreAttributeOrder && "attribute order",
  ].filter(Boolean);
  return names.length > 0 ? ` Differences in ${names.join(" and ")} are ignored.` : "";
}

/** Two documents side by side: what differs, and the unchanged lines around it. */
export function Compare({ pair, onClose }: { pair: Pair; onClose(): void }) {
  const [options, setOptions] = useState(NOTHING_IGNORED);
  const [showAll, setShowAll] = useState(false);
  const ask = useCallback((core: Core) => core.compareFiles(pair.left, pair.right, options), [pair, options]);
  const { answer, problem, retry } = useAnswer(ask);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);

  const markup = answer && [answer.left, answer.right].some((file) => MARKUP.has(file.extension.toLowerCase()));
  return (
    <div className="page">
      <div className="archive-head">
        <Button look="icon" icon={ArrowLeft} aria-label="Back to similar documents" onClick={onClose} />
        <div>
          <h1 ref={heading} tabIndex={-1}>
            Compare documents
          </h1>
          {answer && (
            <p className="muted">
              Text only; layout and pictures are not compared.{ignoring(options)}
              {answer.partial && " Some of the text could not be read, so there may be more."}
              {answer.cut && " Only the first part is shown."}
            </p>
          )}
          {answer &&
            [answer.left, answer.right]
              .filter((file) => file.missing)
              .map((file) => (
                <p key={file.id} role="alert">
                  {`${file.name} could not be reached at the last scan. This is its text as it was last read.`}
                </p>
              ))}
        </div>
      </div>
      {answer && !answer.unread && (
        <div className="compare-options">
          <Option label="Ignore whitespace" title="Hides changes that are only spacing. Spaces around a line, line ends and blank lines are never counted." checked={options.ignoreSpace} set={(on) => setOptions({ ...options, ignoreSpace: on })} />
          <Option label="Ignore case" checked={options.ignoreCase} set={(on) => setOptions({ ...options, ignoreCase: on })} />
          {markup && (
            <Option
              label="Ignore attribute order"
              checked={options.ignoreAttributeOrder}
              set={(on) => setOptions({ ...options, ignoreAttributeOrder: on })}
            />
          )}
          <Option label="Show unchanged lines" checked={showAll} set={setShowAll} />
        </div>
      )}
      {answer && !answer.unread && options.ignoreSpace && <p className="muted small">Ignore whitespace is on: spacing-only changes are hidden.</p>}
      {answer && !answer.unread && options.ignoreCase && (
        <p className="muted small">Ignore case is on: 'Home' and 'home' are treated as equal.</p>
      )}
      {answer && !answer.unread && options.ignoreAttributeOrder && (
        <p className="muted small">Ignore attribute order is on: a tag is the same however its attributes are ordered.</p>
      )}
      {problem ? (
        <Unreadable problem={problem} onRetry={retry} />
      ) : !answer ? (
        <p className="muted">Comparing the text…</p>
      ) : answer.unread ? (
        <NoText left={answer.left} right={answer.right} />
      ) : (
        <Differences
          options={JSON.stringify(options)}
          rows={answer.rows}
          changes={answer.changes}
          left={answer.left}
          right={answer.right}
          showAll={showAll}
        />
      )}
    </div>
  );
}

type OptionProps = { label: string; title?: string; checked: boolean; set(on: boolean): void };

function Option({ label, title, checked, set }: OptionProps) {
  return (
    <label className="compare-option" title={title}>
      <input type="checkbox" checked={checked} onChange={(event) => set(event.target.checked)} />
      {label}
    </label>
  );
}

/** A picture, a program or anything else without text. Only what is known about the two files is said. */
function NoText({ left, right }: { left: FileRow; right: FileRow }) {
  const formats = useFormats();
  const differ = left.size !== right.size;
  return (
    <Panel>
      <Message
        icon={FileWarning}
        title={differ ? "Binary file differs" : "These files cannot be compared as text"}
        text={
          differ
            ? "There is no text to compare, and their sizes are not the same."
            : "There is no text to compare. They are the same size; their contents were not compared."
        }
      />
      <table className="compare">
        <thead>
          <tr>
            <Head file={left} />
            <Head file={right} />
          </tr>
        </thead>
        <tbody>
          <tr>
            {[left, right].map((file) => (
              <td key={file.id} colSpan={2}>
                {formatSize(file.size)}
                {file.modifiedMs !== null && `, changed ${formatWhen(file.modifiedMs, formats)}`}
              </td>
            ))}
          </tr>
        </tbody>
      </table>
    </Panel>
  );
}

/** A number on each side. Null where that side has no line. */
export type Numbers = [number | null, number | null];
export type Line = { id: number; row: CompareRow; numbers: Numbers; /** Blank lines just before this one. */ blank: Numbers[] };
export type Item =
  | ({ kind: "line" } & Omit<Line, "blank">)
  | { kind: "empty"; id: string; numbers: Numbers }
  | { kind: "hidden"; id: string; count: number; blank: boolean; /** False when the lines were never sent. */ opens: boolean };

/**
 * The number of each line on each side. A text or code file has real line numbers, and a jump in them is
 * blank lines, which are not kept. Other documents are compared piece by piece, mostly sentences, so their
 * pieces are counted, with those that are left out.
 */
function numbered(rows: readonly CompareRow[]): Line[] {
  const count = [0, 0];
  // The real number of the line last seen on each side. Unknown after lines that were left out.
  const last: (number | null)[] = [0, 0];
  return rows.map((row, id) => {
    const missed: number[][] = [[], []];
    const numbers = [row.left, row.right].map((side, at) => {
      count[at] = (count[at] ?? 0) + row.skipped + (side ? 1 : 0);
      if (row.skipped > 0) last[at] = null;
      if (!side) return null;
      const real = side.place.kind === "lines" ? side.place.number : null;
      const before = last[at] ?? null;
      for (let each = (before ?? Infinity) + 1; each < (real ?? 0); each += 1) missed[at]?.push(each);
      last[at] = real;
      return real ?? count[at] ?? 0;
    }) as Numbers;
    const blank = Array.from(
      { length: Math.max(missed[0]?.length ?? 0, missed[1]?.length ?? 0) },
      (_, at): Numbers => [missed[0]?.[at] ?? null, missed[1]?.[at] ?? null],
    );
    return { id, row, numbers, blank };
  });
}

function same(line: Line | undefined): boolean {
  return line !== undefined && line.row.change === null && line.row.skipped === 0;
}

/** Puts away blank lines, and the unchanged lines that are far from every change, unless they were asked for. */
export function folded(rows: readonly CompareRow[], opened: ReadonlySet<string>, showAll: boolean): Item[] {
  const lines = numbered(rows);
  const items: Item[] = [];
  const put = ({ blank, ...line }: Line) => {
    const id = `blank ${line.id}`;
    if (blank.length > 0 && !showAll && !opened.has(id)) {
      items.push({ kind: "hidden", id, count: blank.length, blank: true, opens: true });
    } else {
      for (const numbers of blank) items.push({ kind: "empty", id: `${id} ${numbers.join(" ")}`, numbers });
    }
    items.push({ kind: "line", ...line });
  };
  for (let at = 0; at < lines.length; ) {
    const line = lines[at] as Line;
    if (line.row.skipped > 0) {
      // Too long a document: these were never sent, so they cannot be opened.
      items.push({ kind: "hidden", id: `gap ${line.id}`, count: line.row.skipped, blank: false, opens: false });
      at += 1;
    } else if (!same(line)) {
      put(line);
      at += 1;
    } else {
      let end = at;
      while (same(lines[end])) end += 1;
      const from = at === 0 ? at : Math.min(end, at + CONTEXT);
      const to = end === lines.length ? end : Math.max(from, end - CONTEXT);
      const id = `same ${line.id}`;
      const hide = !showAll && !opened.has(id) && to - from > 0;
      for (let each = at; each < end; each += 1) {
        if (hide && each >= from && each < to) {
          if (each === from) items.push({ kind: "hidden", id, count: to - from, blank: false, opens: true });
        } else put(lines[each] as Line);
      }
      at = end;
    }
  }
  return items;
}

const KINDS = ["changed", "added", "removed"] as const;

/** How many lines were rewritten, are only in the second file, or only in the first. */
function totals(rows: readonly CompareRow[]): [(typeof KINDS)[number], number][] {
  const counts = { changed: 0, added: 0, removed: 0 };
  for (const row of rows) {
    if (row.change !== null) counts[row.left && row.right ? "changed" : row.right ? "added" : "removed"] += 1;
  }
  return KINDS.filter((kind) => counts[kind] > 0).map((kind) => [kind, counts[kind]]);
}

/** "2 changes (1 changed line, 1 removed line)" */
function summary(changes: number, rows: readonly CompareRow[]): string {
  const lines = totals(rows).map(([kind, count]) => formatCount(count, `${kind} line`));
  return `${formatCount(changes, "change")} (${lines.join(", ")})`;
}

type DifferencesProps = {
  rows: readonly CompareRow[];
  changes: number;
  left: FileRow;
  right: FileRow;
  showAll: boolean;
  /** Other options make other rows, so blocks that were opened are closed again. */
  options: string;
};

function Differences({ rows, changes, left, right, showAll, options }: DifferencesProps) {
  const [chosen, setAt] = useState(1);
  const [margin, setMargin] = useState(0);
  const [unfolded, setUnfolded] = useState({ options, ids: new Set<string>() });
  const opened = useMemo(() => (unfolded.options === options ? unfolded.ids : new Set<string>()), [unfolded, options]);
  const open = (id: string) => setUnfolded({ options, ids: new Set([...opened, id]) });
  const table = useRef<HTMLTableElement>(null);
  const items = useMemo(() => folded(rows, opened, showAll), [rows, opened, showAll]);
  const last = rows.findLast((row) => row.change !== null)?.change ?? 0;
  // The first change is where a comparison opens. Other options keep the place, as far as there still is one.
  const at = last && Math.min(chosen, last);

  const many = items.length > MANY;
  const scroller = () => table.current?.closest<HTMLElement>(".content") ?? null;
  // oxlint-disable-next-line react/incompatible-library -- only its rows and its jumps are used here
  const list = useVirtualizer({
    count: items.length,
    enabled: many,
    getScrollElement: scroller,
    estimateSize: () => ROW_HEIGHT,
    overscan: 20,
    scrollMargin: margin,
  });

  // Where the rows start inside what scrolls.
  useLayoutEffect(() => {
    const view = scroller();
    const body = table.current?.tBodies[0];
    if (view && body) setMargin(body.getBoundingClientRect().top - view.getBoundingClientRect().top + view.scrollTop);
  }, [many]);

  const focus = (change: number) => {
    const row = table.current?.querySelector<HTMLElement>(`[data-change="${change}"]`);
    row?.scrollIntoView({ block: "center" });
    row?.focus({ preventScroll: true });
    return Boolean(row);
  };
  // The counter follows the person's own scrolling, not the jumps made here.
  const byHand = useRef(false);
  const goTo = (change: number) => {
    byHand.current = false;
    setAt(change);
    if (focus(change)) return;
    // It is far away and not drawn yet.
    const index = items.findIndex((item) => item.kind === "line" && item.row.change === change);
    list.scrollToIndex(index, { align: "center" });
    requestAnimationFrame(() => requestAnimationFrame(() => focus(change)));
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey || last === 0) return;
      const typing = event.target instanceof HTMLInputElement && event.target.type !== "checkbox";
      let step = 0;
      if (event.key === "F7") step = event.shiftKey ? -1 : 1;
      else if (!typing && event.key === "n") step = 1;
      else if (!typing && event.key === "p") step = -1;
      if (!step) return;
      event.preventDefault();
      goTo(Math.min(last, Math.max(1, at + step)));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  useEffect(() => {
    table.current?.querySelector('[data-change="1"]')?.scrollIntoView?.({ block: "nearest" });
  }, []);

  useEffect(() => {
    const view = scroller();
    const own = table.current;
    if (!view || !own) return;
    const hand = () => {
      byHand.current = true;
    };
    const onScroll = () => {
      if (!byHand.current) return;
      const box = view.getBoundingClientRect();
      const middle = box.top + box.height / 2;
      let nearest: [number, number] | null = null;
      for (const row of own.querySelectorAll<HTMLElement>("[data-change]")) {
        const place = row.getBoundingClientRect();
        if (place.bottom < box.top || place.top > box.bottom) continue;
        const far = Math.abs(place.top + place.height / 2 - middle);
        if (!nearest || far < nearest[0]) nearest = [far, Number(row.dataset.change)];
      }
      if (nearest) setAt(nearest[1]);
    };
    const onClick = (event: Event) => {
      const row = (event.target as Element).closest<HTMLElement>("[data-in-change]");
      if (row) setAt(Number(row.dataset.inChange));
    };
    view.addEventListener("wheel", hand, { passive: true });
    view.addEventListener("touchmove", hand, { passive: true });
    view.addEventListener("scroll", onScroll, { passive: true });
    own.addEventListener("click", onClick);
    return () => {
      view.removeEventListener("wheel", hand);
      view.removeEventListener("touchmove", hand);
      view.removeEventListener("scroll", onScroll);
      own.removeEventListener("click", onClick);
    };
  }, []);

  const drawn = many ? list.getVirtualItems() : null;
  const shown = drawn ? drawn.map((each) => each.index) : items.map((_, index) => index);
  const above = drawn?.[0] ? drawn[0].start - margin : 0;
  const below = drawn?.length ? list.getTotalSize() - ((drawn.at(-1)?.end ?? 0) - margin) : 0;
  return (
    <>
      {changes > 0 && (
        <div className="compare-bar">
          <output>
            <strong>{`Change ${at} of ${last}`}</strong>
          </output>
          <span>{summary(changes, rows)}</span>
          {totals(rows).map(([kind]) => (
            <span key={kind} className="compare-total">
              <span className={`compare-key compare-key-${kind}`} aria-hidden />
              {kind}
            </span>
          ))}
          <span className="compare-steps">
            <Button small icon={ChevronUp} title="Shift+F7 or P" disabled={at <= 1} onClick={() => goTo(at - 1)}>
              Previous change
            </Button>
            <Button small icon={ChevronDown} title="F7 or N" disabled={at >= last} onClick={() => goTo(at + 1)}>
              Next change
            </Button>
          </span>
        </div>
      )}
      <Panel>
        {changes === 0 && (
          <Message
            icon={CopyCheck}
            title="No differences"
            text="The text is the same. The files can still differ in layout, pictures or details such as the author."
          />
        )}
        <table ref={table} className="compare">
          <colgroup>
            <col className="compare-narrow" />
            <col />
            <col className="compare-narrow" />
            <col />
          </colgroup>
          <thead>
            <tr>
              <Head file={left} />
              <Head file={right} />
            </tr>
          </thead>
          <tbody>
            <Spacer height={above} />
            {shown.map((index) => {
              const item = items[index] as Item;
              const measure = many ? list.measureElement : undefined;
              if (item.kind === "hidden") {
                const what = item.blank ? "blank line" : "unchanged line";
                const label = `${formatCount(item.count, what)} hidden`;
                return (
                  <tr key={`hidden ${item.id}`} ref={measure} data-index={index}>
                    <td colSpan={4} className="compare-gap small muted">
                      {!item.opens ? (
                        label
                      ) : (
                        <Button
                          look="link"
                          icon={UnfoldVertical}
                          title="Show these lines"
                          onClick={() => open(item.id)}
                        >
                          {label}
                        </Button>
                      )}
                    </td>
                  </tr>
                );
              }
              if (item.kind === "empty") {
                return (
                  <tr key={item.id} ref={measure} data-index={index}>
                    {item.numbers.map((number, side) => (
                      <Fragment key={side === 0 ? "left" : "right"}>
                        <td className="compare-number">{number}</td>
                        <td>{number !== null && <span className="hidden">Blank line</span>}</td>
                      </Fragment>
                    ))}
                  </tr>
                );
              }
              let earlier = index - 1;
              while (items[earlier] && items[earlier]?.kind !== "line") earlier -= 1;
              const before = items[earlier];
              return (
                <Row
                  key={`line ${item.id}`}
                  index={index}
                  measure={measure}
                  row={item.row}
                  numbers={item.numbers}
                  current={item.row.change !== null && item.row.change === at}
                  first={item.row.change !== null && !(before?.kind === "line" && before.row.change === item.row.change)}
                  left={left}
                  right={right}
                />
              );
            })}
            <Spacer height={below} />
          </tbody>
        </table>
      </Panel>
    </>
  );
}

/** Stands in for the rows that are not drawn. */
function Spacer({ height }: { height: number }) {
  if (height <= 0) return null;
  return (
    <tr aria-hidden>
      {/* oxlint-disable-next-line jsx-a11y/control-has-associated-label -- nothing is in it */}
      <td colSpan={4} style={{ height, padding: 0 }} />
    </tr>
  );
}

function Head({ file }: { file: FileRow }) {
  const actions = useFileActions();
  return (
    <th scope="col" colSpan={2}>
      <span className="path">{file.name}</span>
      <span className="small muted path">{file.displayFolder}</span>
      <Button
        look="link"
        aria-label={`Show ${file.name} in folder`}
        disabled={file.missing}
        onClick={() => void actions.reveal(file)}
      >
        Show in folder
      </Button>
    </th>
  );
}

type RowProps = {
  index: number;
  measure: ((element: Element | null) => void) | undefined;
  row: CompareRow;
  numbers: Numbers;
  current: boolean;
  first: boolean;
  left: FileRow;
  right: FileRow;
};

function Row({ index, measure, row, numbers, current, first, left, right }: RowProps) {
  const changed = row.change !== null;
  return (
    <tr
      ref={measure}
      data-index={index}
      className={current ? "compare-current" : undefined}
      data-change={first ? row.change : undefined}
      data-in-change={row.change ?? undefined}
      tabIndex={first ? -1 : undefined}
    >
      <Side side={row.left} number={numbers[0]} file={left} change={changed ? (row.right ? "changed" : "removed") : null} />
      <Side side={row.right} number={numbers[1]} file={right} change={changed ? (row.left ? "changed" : "added") : null} />
    </tr>
  );
}

const SIGNS = { changed: "~ ", removed: "\u2212 ", added: "+ " };

type SideProps = { side: CompareSide | null; number: number | null; file: FileRow; change: "changed" | "removed" | "added" | null };

function Side({ side, number, file, change }: SideProps) {
  const actions = useFileActions();
  if (!side) {
    return (
      <>
        <td className="compare-number compare-absent" aria-label="No line" />
        <td className="compare-absent">
          <span className="hidden">Not in this file</span>
        </td>
      </>
    );
  }
  const gutter = <td className={change ? `compare-number compare-${change}` : "compare-number"}>{number}</td>;
  if (!change) {
    return (
      <>
        {gutter}
        <td>
          <MarkedText parts={side.text} />
        </td>
      </>
    );
  }
  // A line number is already beside a line of a text file.
  const place = side.place.kind === "lines" ? null : placeName(side.place);
  return (
    <>
      {gutter}
      <td className={`compare-${change}`}>
        <span aria-hidden>{SIGNS[change]}</span>
        <MarkedText parts={side.text} />
        {place && (
          <Button
            look="link"
            className="compare-place"
            title={`Open ${file.name}`}
            aria-label={`${place}: open ${file.name}`}
            disabled={file.missing || file.cloudOnly}
            onClick={() => void actions.open(file)}
          >
            {place}
          </Button>
        )}
      </td>
    </>
  );
}
