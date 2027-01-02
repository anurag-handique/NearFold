// Only some of the rows exist at any time, which a real <table> cannot express.
/* oxlint-disable jsx-a11y/prefer-tag-over-role */
import { useVirtualizer } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp } from "lucide-react";
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode, type Ref } from "react";
import { FolderMark, readLooks, rootOf } from "../../shared/folder-looks";
import { useTextScale, useTheme } from "../../app/appearance";
import { useAppState, useFormats, useKeys, useSetting } from "../../app/context";
import { pressed } from "../../app/shortcuts";
import type { FileRow, GroupBy, Sort } from "../../bridge/types";
import { FileIcon, fileTypeName } from "../../shared/file-types";
import { formatDate, formatSize } from "../../shared/format";
import { highlight } from "../../shared/highlight";
import { splitEnd, withinRoot } from "../../shared/paths";
import { Splitter, widthOf } from "../../shared/Splitter";
import { usualOrder } from "./query";
import { SmallPicture } from "./SmallPicture";
import { nextLine, readWidths, shownColumns, toLines, WIDTHS, writeWidths, type Column, type Order, type Widths } from "./view";

type FileTableProps = {
  ref: Ref<HTMLDivElement>;
  rows: readonly FileRow[];
  text: string;
  /** How the rows are grouped, as they were asked for. */
  group: GroupBy;
  more: boolean;
  selected: FileRow | undefined;
  order: Order;
  onOrder(order: Order): void;
  onSelect(file: FileRow): void;
  onOpen(file: FileRow): void;
  onReveal(file: FileRow): void;
  onDoubleClick(file: FileRow): void;
  onMenu(file: FileRow, at: { left: number; top: number }): void;
  /** Shows the text of the selected file, or hides it. */
  onPeek(): void;
  /** The last loaded row is close to being shown. */
  onEnd(): void;
};

const COLUMNS: Readonly<Record<Column | "name", { label: string; sort?: Sort; end?: boolean }>> = {
  name: { label: "Name", sort: "name" },
  folder: { label: "Folder" },
  type: { label: "Type" },
  size: { label: "Size", sort: "size", end: true },
  modified: { label: "Modified", sort: "modified", end: true },
};
/** As wide as they are before the person moves their edges. */
const USUAL_WIDTHS: Readonly<Record<Column, string>> = { folder: "minmax(0, min(11.875rem, 28%))", type: "8rem", size: "5rem", modified: "7.25rem" };
const PIXELS = 16;
/** The pictures: how large they are on the page, and how many pixels are asked for, enough for a sharp screen. */
const PICTURES: Readonly<Record<string, { rem: number; side: number }>> = {
  small: { rem: 6, side: 160 },
  medium: { rem: 9, side: 256 },
  large: { rem: 14, side: 384 },
};
/** The name under a picture, and the room around both. */
const TILE = { width: 1, height: 3.75 };
const DENSE_ROW = 24;
/** As --row in tokens.css. */
const ROW_HEIGHTS: Readonly<Record<string, number>> = { compact: 28, comfortable: 32, roomy: 40 };
const ROWS_BEFORE_END = 50;

/** Only the rows on screen exist, so a very long list costs no more than a short one. */
export function FileTable(props: FileTableProps) {
  const { ref, rows, text, group, more, selected, order, onOrder, onSelect, onEnd } = props;
  const scroller = useRef<HTMLDivElement>(null);
  const id = useId();
  const rowId = (file: FileRow) => `${id}-${file.id}`;
  const density = useSetting("appearance.density").value;
  const view = useSetting("files.view").value;
  const size = PICTURES[useSetting("files.pictureSize").value] ?? PICTURES["medium"]!;
  const pictures = view === "grid";
  const columns = shownColumns(useSetting("files.columns").value);
  const scale = useTextScale();
  const { keys } = useKeys();
  const rem = PIXELS * scale;
  const across = useAcross(scroller, pictures ? (size.rem + TILE.width) * rem : 0);
  const height = Math.round(pictures ? (size.rem + TILE.height) * rem : (view === "compact" ? DENSE_ROW : (ROW_HEIGHTS[density] ?? 32)) * scale);
  // The headings stay in view above the rows, inside the same scrolling box.
  const head = pictures ? 0 : Math.round(28 * scale);
  const groupHead = Math.round(32 * scale);
  const lines = useMemo(() => toLines(rows, group, across), [rows, group, across]);
  // oxlint-disable-next-line react/incompatible-library -- nothing it returns is memoised here
  const list = useVirtualizer({
    count: lines.length,
    getScrollElement: () => scroller.current,
    estimateSize: (index) => (lines[index] && "heading" in lines[index] ? groupHead : height),
    overscan: pictures ? 2 : 10,
    scrollMargin: head,
    scrollPaddingStart: head,
    getItemKey: (index) => lines[index]?.key ?? index,
  });
  const visible = list.getVirtualItems();
  const end = lines[visible.at(-1)?.index ?? 0];
  const last = end && "files" in end ? end.from + end.files.length - 1 : 0;

  useEffect(() => list.measure(), [list, height, head, groupHead, lines]);
  useEffect(() => {
    if (more && last >= rows.length - ROWS_BEFORE_END) onEnd();
  }, [more, last, rows, onEnd]);
  // A new search starts at the top.
  useEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [text, order.sort, order.descending, group]);

  const at = selected ? rows.indexOf(selected) : -1;
  const lineOf = (index: number) => lines.findIndex((line) => "files" in line && index >= line.from && index < line.from + line.files.length);
  const goTo = (index: number) => {
    const next = Math.max(0, Math.min(index, rows.length - 1));
    const file = rows[next];
    if (!file) return;
    onSelect(file);
    // The heading of the first group comes into view with its first file.
    list.scrollToIndex(next === 0 ? 0 : lineOf(next));
  };

  function onKeyDown(event: KeyboardEvent) {
    // The column headings are buttons with keys of their own.
    if (!selected || event.target !== event.currentTarget) return;
    const page = Math.max(1, Math.floor((scroller.current?.clientHeight ?? 0) / height) - (pictures ? 1 : 3)) * across;
    const move: Record<string, number> = {
      ArrowDown: pictures ? nextLine(lines, at, 1) : at + 1,
      ArrowUp: pictures ? nextLine(lines, at, -1) : at - 1,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: rows.length - 1,
      ...(pictures && { ArrowRight: at + 1, ArrowLeft: at - 1 }),
    };
    const next = move[event.key];
    if (next !== undefined && !event.ctrlKey && !event.altKey) goTo(next);
    else if (pressed(event) === keys.reveal) props.onReveal(selected);
    else if (event.key === "Enter" && !event.ctrlKey) props.onOpen(selected);
    else if (event.key === " " && !event.ctrlKey) props.onPeek();
    else if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
      const box = document.getElementById(rowId(selected))?.getBoundingClientRect();
      if (box) props.onMenu(selected, { left: box.left + 32, top: box.bottom });
    } else return;
    event.preventDefault();
  }

  const { style, show, set } = useColumnWidths(scroller, columns);
  const shown = visible.some((item) => {
    const line = lines[item.index];
    return line && "files" in line && at >= line.from && at < line.from + line.files.length;
  });
  const body = (
    <div className="table-space" role="rowgroup" style={{ height: list.getTotalSize() }}>
      {visible.map((item) => {
        const line = lines[item.index];
        if (!line) return null;
        const place = { height: item.size, transform: `translateY(${item.start - head}px)` };
        if ("heading" in line) {
          return (
            <div key={item.key} role="row" className="table-group" style={place}>
              <div role="gridcell" aria-colspan={pictures ? across : columns.length + 1} className="cut" title={line.heading}>
                {line.heading}
              </div>
            </div>
          );
        }
        if (pictures) {
          return (
            <div key={item.key} role="row" className="tiles" aria-rowindex={item.index + 1} style={{ ...place, gridTemplateColumns: `repeat(${across}, minmax(0, 1fr))` }}>
              {line.files.map((file) => (
                <Tile key={file.id} {...props} id={rowId(file)} file={file} selected={file.id === selected?.id} side={size.side} />
              ))}
            </div>
          );
        }
        const file = line.files[0];
        return (
          file && <Row key={item.key} {...props} id={rowId(file)} columns={columns} file={file} index={item.index} selected={file.id === selected?.id} style={place} />
        );
      })}
    </div>
  );
  return (
    <div
      ref={(element) => {
        scroller.current = element;
        if (typeof ref === "function") ref(element);
        else if (ref) ref.current = element;
      }}
      className="table"
      data-view={view}
      role="grid"
      aria-label="Files"
      aria-rowcount={more ? -1 : lines.length + (pictures ? 0 : 1)}
      aria-colcount={pictures ? across : columns.length + 1}
      aria-activedescendant={selected && shown ? rowId(selected) : undefined}
      tabIndex={0}
      onKeyDown={onKeyDown}
      style={{ ...style, "--picture": `${size.rem}rem` } as CSSProperties}
    >
      {!pictures && (
        <div role="rowgroup" className="table-head">
          <div role="row" className="table-row" aria-rowindex={1} style={{ height: head }}>
            {(["name", ...columns] as const).map((column) => {
              const { label, sort, end: right } = COLUMNS[column];
              const sorted = sort === order.sort;
              const Arrow = order.descending ? ArrowDown : ArrowUp;
              return (
                <div
                  key={column}
                  role="columnheader"
                  data-column={column}
                  className={right ? "end" : undefined}
                  aria-sort={sorted ? (order.descending ? "descending" : "ascending") : undefined}
                >
                  {column !== "name" && <ColumnEdge column={column} label={label} scroller={scroller} onShow={show} onSet={set} />}
                  {sort ? (
                    <button type="button" onClick={() => onOrder(sorted ? { sort, descending: !order.descending } : usualOrder(sort))}>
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
      )}
      {body}
    </div>
  );
}

/** How many pictures fit beside each other. One without a width of their own. */
function useAcross(scroller: { current: HTMLDivElement | null }, width: number): number {
  const [across, setAcross] = useState(1);
  useLayoutEffect(() => {
    const element = scroller.current;
    if (!element || width === 0) return undefined;
    const measure = () => setAcross(Math.max(1, Math.floor(element.clientWidth / width)));
    measure();
    const size = new ResizeObserver(measure);
    size.observe(element);
    return () => size.disconnect();
  }, [scroller, width]);
  return width === 0 ? 1 : across;
}

const columnStyle = (column: Column) => `--column-${column}`;
/** The name takes what the others leave. */
const template = (columns: readonly Column[]) => ["minmax(8rem, 1fr)", ...columns.map((column) => `var(${columnStyle(column)}, ${USUAL_WIDTHS[column]})`)].join(" ");

/** The widths of the columns, as styles, so that moving an edge does not render the list again. */
function useColumnWidths(scroller: { current: HTMLDivElement | null }, columns: readonly Column[]) {
  const stored = useSetting("files.columnWidths");
  const widths = useMemo(() => readWidths(stored.value), [stored.value]);
  const show = useCallback(
    (column: Column, width: number | null) => {
      if (width === null) scroller.current?.style.removeProperty(columnStyle(column));
      else scroller.current?.style.setProperty(columnStyle(column), `${width}rem`);
    },
    [scroller],
  );
  useLayoutEffect(() => {
    for (const column of columns) show(column, widths[column] === undefined ? null : widths[column] / PIXELS);
  });
  return {
    style: { "--columns": template(columns), "--columns-narrow": template(columns.filter((column) => column !== "folder" && column !== "type")) } as CSSProperties,
    show,
    set: (column: Column, width: number | null) => {
      const next: Widths = { ...widths };
      if (width === null) delete next[column];
      else next[column] = Math.min(WIDTHS.most, width * PIXELS);
      stored.set(writeWidths(next));
    },
  };
}

type ColumnEdgeProps = {
  column: Column;
  label: string;
  scroller: { current: HTMLDivElement | null };
  onShow(column: Column, width: number | null): void;
  onSet(column: Column, width: number | null): void;
};

/** The left edge of a column. The name takes what the others leave. */
function ColumnEdge({ column, label, scroller, onShow, onSet }: ColumnEdgeProps) {
  const cell = () => scroller.current?.querySelector(`[data-column="${column}"]`);
  const size = readWidths(useSetting("files.columnWidths").value)[column];
  const now = (size ?? 96) / PIXELS;
  return (
    <Splitter
      label={`Width of ${label}`}
      className="splitter-column"
      grows="left"
      size={now}
      min={WIDTHS.min / PIXELS}
      max={() => widthOf(cell()) + Math.max(0, widthOf(scroller.current?.querySelector('[data-column="name"]')) - 8)}
      measure={() => widthOf(cell())}
      onMove={(width) => onShow(column, width)}
      onEnd={(width) => onSet(column, width)}
      onReset={() => {
        onShow(column, null);
        onSet(column, null);
      }}
    />
  );
}

type ItemProps = Pick<FileTableProps, "text" | "onSelect" | "onDoubleClick" | "onMenu"> & { id: string; file: FileRow; selected: boolean };

/** What pressing a file does, the same in the list and among the pictures. */
function useItem({ file, onSelect, onDoubleClick, onMenu }: ItemProps) {
  const single = useSetting("general.clicks").value === "single";
  return {
    name: { className: single ? "cut name-link" : "cut", onClick: single ? () => onDoubleClick(file) : undefined },
    item: {
      onClick: () => onSelect(file),
      onDoubleClick: () => !single && onDoubleClick(file),
      onContextMenu: (event: { preventDefault(): void; clientX: number; clientY: number }) => {
        event.preventDefault();
        onSelect(file);
        onMenu(file, { left: event.clientX, top: event.clientY });
      },
    },
  };
}

type RowProps = ItemProps & { index: number; columns: readonly Column[]; style: CSSProperties };

function Row(props: RowProps) {
  const { id, file, index, selected, columns, style, text } = props;
  const { roots } = useAppState();
  const formats = useFormats();
  const theme = useTheme();
  const { name, item } = useItem(props);
  const looks = useSetting("appearance.folderLooks").value;
  const look = looks === "none" ? undefined : readLooks(looks).get(rootOf(file.displayFolder, roots)?.id ?? 0);
  const [start, end] = splitEnd(withinRoot(file.displayFolder, roots.map((root) => root.displayPath)));
  const cells: Record<Column, ReactNode> = {
    folder: (
      <div key="folder" role="gridcell" data-column="folder" className="cell-folder muted" title={file.displayFolder}>
        {look && <FolderMark look={look} theme={theme} />}
        <span className="cut">{start}</span>
        <span className="cut">{end}</span>
      </div>
    ),
    type: (
      <div key="type" role="gridcell" data-column="type" className="cut muted">
        {fileTypeName(file.extension)}
      </div>
    ),
    size: (
      <div key="size" role="gridcell" className="end">
        {formatSize(file.size)}
      </div>
    ),
    modified: (
      <div key="modified" role="gridcell" className="end">
        {formatDate(file.modifiedMs, formats)}
      </div>
    ),
  };
  return (
    // The keyboard is handled once for the whole list, above.
    // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
    <div
      id={id}
      role="row"
      aria-rowindex={index + 2}
      aria-selected={selected}
      className={file.missing ? "table-row table-row-missing" : "table-row"}
      style={style}
      {...item}
    >
      <div role="gridcell" className="cell-name">
        <FileIcon extension={file.extension} />
        {/* The keyboard opens the selected file with Enter, as before. */}
        {/* oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions */}
        <span {...name}>
          <FileName file={file} text={text} />
        </span>
      </div>
      {columns.map((column) => cells[column])}
    </div>
  );
}

/** A file as a picture with its name under it. */
function Tile(props: ItemProps & { side: number }) {
  const { id, file, selected, text, side } = props;
  const { name, item } = useItem(props);
  return (
    // The keyboard is handled once for the whole list, above.
    // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
    <div id={id} role="gridcell" aria-selected={selected} className={file.missing ? "tile table-row-missing" : "tile"} title={`${file.name}\n${file.displayFolder}`} {...item}>
      <span className="tile-picture">
        <SmallPicture file={file} side={side}>
          <FileIcon large extension={file.extension} />
        </SmallPicture>
      </span>
      {/* oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions */}
      <span {...name}>
        <FileName file={file} text={text} />
      </span>
      <span className="small muted">{formatSize(file.size)}</span>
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
