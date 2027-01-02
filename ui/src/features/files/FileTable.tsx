// Only some of the rows exist at any time, which a real <table> cannot express.
/* oxlint-disable jsx-a11y/prefer-tag-over-role */
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp } from "lucide-react";
import { useEffect, useRef, type KeyboardEvent, type Ref } from "react";
import { FolderMark, readLooks, rootOf } from "../../shared/folder-looks";
import { useTextScale, useTheme } from "../../app/appearance";
import { useAppState, useFormats, useKeys, useSetting } from "../../app/context";
import { pressed } from "../../app/shortcuts";
import type { FileRow, Sort } from "../../bridge/types";
import { FileIcon } from "../../shared/file-types";
import { formatDate, formatSize } from "../../shared/format";
import { highlight } from "../../shared/highlight";
import { splitEnd, withinRoot } from "../../shared/paths";
import { usualOrder } from "./query";

type Order = { sort: Sort; descending: boolean };
type FileTableProps = {
  ref: Ref<HTMLDivElement>;
  rows: readonly FileRow[];
  text: string;
  more: boolean;
  selected: FileRow | undefined;
  order: Order;
  onOrder(order: Order): void;
  onSelect(file: FileRow): void;
  onOpen(file: FileRow): void;
  onReveal(file: FileRow): void;
  onDoubleClick(file: FileRow): void;
  onMenu(file: FileRow, at: { left: number; top: number }): void;
  /** The last loaded row is close to being shown. */
  onEnd(): void;
};

const COLUMNS: readonly { label: string; sort?: Sort; end?: boolean }[] = [
  { label: "Name", sort: "name" },
  { label: "Folder" },
  { label: "Size", sort: "size", end: true },
  { label: "Modified", sort: "modified", end: true },
];
/** As --row in tokens.css. */
const ROW_HEIGHTS: Readonly<Record<string, number>> = { compact: 28, comfortable: 32, roomy: 40 };
const ROWS_BEFORE_END = 50;
const rowId = (file: FileRow) => `file-${file.id}`;

/** Only the rows on screen exist, so a very long list costs no more than a short one. */
export function FileTable(props: FileTableProps) {
  const { ref, rows, text, more, selected, order, onOrder, onSelect, onEnd } = props;
  const scroller = useRef<HTMLDivElement>(null);
  const density = useSetting("appearance.density").value;
  const scale = useTextScale();
  const { keys } = useKeys();
  const height = Math.round((ROW_HEIGHTS[density] ?? 32) * scale);
  // The headings stay in view above the rows, inside the same scrolling box.
  const head = Math.round(28 * scale);
  // oxlint-disable-next-line react/incompatible-library -- nothing it returns is memoised here
  const list = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => height,
    overscan: 10,
    scrollMargin: head,
    scrollPaddingStart: head,
    getItemKey: (index) => rows[index]?.id ?? index,
  });
  const visible = list.getVirtualItems();
  const last = visible.at(-1)?.index ?? 0;

  useEffect(() => list.measure(), [list, height, head]);
  useEffect(() => {
    if (more && last >= rows.length - ROWS_BEFORE_END) onEnd();
  }, [more, last, rows, onEnd]);
  // A new search starts at the top.
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [text, order.sort, order.descending]);

  const at = selected ? rows.indexOf(selected) : -1;
  const goTo = (index: number) => {
    const next = Math.max(0, Math.min(index, rows.length - 1));
    const file = rows[next];
    if (!file) return;
    onSelect(file);
    list.scrollToIndex(next);
  };

  function onKeyDown(event: KeyboardEvent) {
    // The column headings are buttons with keys of their own.
    if (!selected || event.target !== event.currentTarget) return;
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 0) / height) - 3);
    const move: Record<string, number> = {
      ArrowDown: at + 1,
      ArrowUp: at - 1,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: rows.length - 1,
    };
    const next = move[event.key];
    if (next !== undefined && !event.ctrlKey && !event.altKey) goTo(next);
    else if (pressed(event) === keys.reveal) props.onReveal(selected);
    else if (event.key === "Enter" && !event.ctrlKey) props.onOpen(selected);
    else if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
      const box = document.getElementById(rowId(selected))?.getBoundingClientRect();
      if (box) props.onMenu(selected, { left: box.left + 32, top: box.bottom });
    } else return;
    event.preventDefault();
  }

  return (
    <div
      ref={(element) => {
        scroller.current = element;
        if (typeof ref === "function") ref(element);
        else if (ref) ref.current = element;
      }}
      className="table"
      role="grid"
      aria-label="Files"
      aria-rowcount={more ? -1 : rows.length + 1}
      aria-colcount={COLUMNS.length}
      aria-activedescendant={selected && visible.some((item) => item.index === at) ? rowId(selected) : undefined}
      tabIndex={0}
      onKeyDown={onKeyDown}
    >
      <div role="rowgroup" className="table-head">
        <div role="row" className="table-row" aria-rowindex={1} style={{ height: head }}>
          {COLUMNS.map(({ label, sort, end }) => {
            const sorted = sort === order.sort;
            const Arrow = order.descending ? ArrowDown : ArrowUp;
            return (
              <div
                key={label}
                role="columnheader"
                className={end ? "end" : undefined}
                aria-sort={sorted ? (order.descending ? "descending" : "ascending") : undefined}
              >
                {sort ? (
                  <button
                    type="button"
                    onClick={() =>
                      onOrder(sorted ? { sort, descending: !order.descending } : usualOrder(sort))
                    }
                  >
                    {label}
                    {sorted && <Arrow className="icon" aria-hidden />}
                  </button>
                ) : (
                  label
                )}
              </div>
            );
          })}
        </div>
      </div>
      <div className="table-space" role="rowgroup" style={{ height: list.getTotalSize() }}>
          {visible.map((item) => {
            const file = rows[item.index];
            return (
              file && (
                <Row
                  key={item.key}
                  {...props}
                  file={file}
                  index={item.index}
                  selected={file.id === selected?.id}
                  top={item.start - head}
                  height={height}
                />
              )
            );
          })}
      </div>
    </div>
  );
}

type RowProps = Pick<FileTableProps, "text" | "onSelect" | "onDoubleClick" | "onMenu"> & {
  file: FileRow;
  index: number;
  selected: boolean;
  top: number;
  height: number;
};

function Row({ file, index, selected, top, height, text, onSelect, onDoubleClick, onMenu }: RowProps) {
  const { roots } = useAppState();
  const formats = useFormats();
  const theme = useTheme();
  const single = useSetting("general.clicks").value === "single";
  const looks = useSetting("appearance.folderLooks").value;
  const look = looks === "none" ? undefined : readLooks(looks).get(rootOf(file.displayFolder, roots)?.id ?? 0);
  const [start, end] = splitEnd(withinRoot(file.displayFolder, roots.map((root) => root.displayPath)));
  return (
    // The keyboard is handled once for the whole list, above.
    // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
    <div
      id={rowId(file)}
      role="row"
      aria-rowindex={index + 2}
      aria-selected={selected}
      className={file.missing ? "table-row table-row-missing" : "table-row"}
      style={{ height, transform: `translateY(${top}px)` }}
      onClick={() => onSelect(file)}
      onDoubleClick={() => !single && onDoubleClick(file)}
      onContextMenu={(event) => {
        event.preventDefault();
        onSelect(file);
        onMenu(file, { left: event.clientX, top: event.clientY });
      }}
    >
      <div role="gridcell" className="cell-name">
        <FileIcon extension={file.extension} />
        {/* The keyboard opens the selected file with Enter, as before. */}
        {/* oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions */}
        <span className={single ? "cut name-link" : "cut"} onClick={single ? () => onDoubleClick(file) : undefined}>
          <FileName file={file} text={text} />
        </span>
      </div>
      <div role="gridcell" className="cell-folder muted" title={file.displayFolder}>
        {look && <FolderMark look={look} theme={theme} />}
        <span className="cut">{start}</span>
        <span className="cut">{end}</span>
      </div>
      <div role="gridcell" className="end">
        {formatSize(file.size)}
      </div>
      <div role="gridcell" className="end">
        {formatDate(file.modifiedMs, formats)}
      </div>
    </div>
  );
}

function FileName({ file, text }: { file: FileRow; text: string }) {
  const showExtension = useSetting("general.showExtensions").value === "on";
  const ending = `.${file.extension}`;
  const hide = !showExtension && file.extension !== "" && file.name.toLowerCase().endsWith(ending);
  const name = hide ? file.name.slice(0, -ending.length) || file.name : file.name;
  return highlight(name, text).map((part) =>
    part.match ? <mark key={part.start}>{part.text}</mark> : <span key={part.start}>{part.text}</span>,
  );
}
