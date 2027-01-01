import {
  Copy,
  ExternalLink,
  FileSearch as FileSearchIcon,
  FolderOpen,
  History,
  Info,
  RefreshCw,
  Tag,
  TriangleAlert,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type Ref } from "react";
import { useNarrow } from "../../app/appearance";
import { useApp, useAppState, useKeys, useSetting } from "../../app/context";
import type { FileRow, Sort } from "../../bridge/types";
import { Button, Message } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Menu } from "../../shared/Menu";
import { FormerPlaces } from "../recent/FormerPlaces";
import { Recent } from "../recent/Recent";
import { useAddFolder } from "../use-add-folder";
import { Archive } from "./Archive";
import { Details } from "./Details";
import { FileTable } from "./FileTable";
import { Filters, SortMenu, WhereToSearch } from "./Filters";
import { Inside } from "./Inside";
import { NO_FILTERS, hasFilters, toQuery, type FileSearch } from "./query";
import { Saved, SavedMenu } from "./Saved";
import { useFileActions } from "./use-file-actions";
import { useResults } from "./use-results";

type FilesProps = {
  search: FileSearch;
  /** Starts with the recent files. */
  recent: boolean;
  onChange(change: Partial<FileSearch>): void;
  /** The details pane when it opens over the table, in a narrow window. */
  overlay: boolean;
  onOverlay(open: boolean): void;
  tableRef: Ref<HTMLDivElement>;
};

export function Files(props: FilesProps) {
  const { roots, texts, meaning } = useAppState();
  const [open, setOpen] = useState<{ archive?: FileRow; recent?: true; former?: string; search: FileSearch } | null>(
    props.recent ? { recent: true, search: props.search } : null,
  );
  const addFolder = useAddFolder();
  if (roots.length === 0) {
    return (
      <Message icon={FolderOpen} title="No folders added" text="Add a folder to start searching.">
        <Button look="main" onClick={addFolder}>
          Add folder
        </Button>
      </Message>
    );
  }
  // Another search leaves the archive, the recent files or the list of saved searches.
  if (open?.search === props.search) {
    const close = () => setOpen(null);
    if (open.former !== undefined) return <FormerPlaces text={open.former} onClose={close} />;
    if (open.recent) return <Recent onClose={close} onFormer={() => setOpen({ former: "", search: props.search })} />;
    return open.archive ? (
      <Archive key={open.archive.id} file={open.archive} onClose={close} />
    ) : (
      <Saved search={props.search} onRun={props.onChange} onClose={close} />
    );
  }
  const list = {
    ...props,
    onLookInside: (archive: FileRow) => setOpen({ archive, search: props.search }),
    onManageSaved: () => setOpen({ search: props.search }),
    onRecent: () => setOpen({ recent: true, search: props.search }),
    onFormer: (text: string) => setOpen({ former: text, search: props.search }),
  };
  if (texts && meaning && props.search.meaning) return <Inside byMeaning {...list} />;
  return texts && props.search.inside ? <Inside {...list} /> : <Names {...list} />;
}

export type ListProps = FilesProps & { onLookInside(file: FileRow): void; onManageSaved(): void; onRecent(): void; onFormer(text: string): void };

function Names({ search, onChange, overlay, onOverlay, tableRef, onLookInside, onManageSaved, onRecent, onFormer }: ListProps) {
  const { store, showDialog } = useApp();
  const sort = useSetting("search.sort").value as Sort;
  const doubleClick = useSetting("general.doubleClick").value;
  const pane = useSetting("appearance.detailsPane");
  const narrow = useNarrow();
  const actions = useFileActions();
  const { show } = useKeys();
  const query = useMemo(() => toQuery(search, sort), [search, sort]);
  const { rows, text, more, error, outdated, slow, loadMore, retry } = useResults(query, store.core.searchFiles);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ file: FileRow; at: { left: number; top: number } } | null>(null);

  const found = rows?.findIndex((row) => row.id === selectedId) ?? -1;
  const selected = rows?.[Math.max(found, 0)];
  const select = useCallback((file: FileRow) => setSelectedId(file.id), []);
  useEffect(() => {
    if (!narrow) onOverlay(false);
  }, [narrow, onOverlay]);

  const showPane = selected !== undefined && (narrow ? overlay : pane.value === "on");
  const showDetails = () => (narrow ? onOverlay(true) : pane.set("on"));
  return (
    <div className="files" data-pane={showPane || undefined} data-overlay={(showPane && narrow) || undefined}>
      <h1 className="hidden">Files</h1>
      <div className="files-main">
        <div className="filters">
          <WhereToSearch search={search} onChange={onChange} />
          <Filters search={search} onChange={onChange} />
          <span className="filters-end">
            <output className="small muted">
              {rows && (more ? `First ${formatCount(rows.length, "file")}` : formatCount(rows.length, "file"))}
            </output>
            {outdated && (
              <Button small icon={RefreshCw} title="The index has changed since this list was made" onClick={retry}>
                Update list
              </Button>
            )}
            <Button small icon={History} onClick={onRecent}>
              Recent
            </Button>
            <SavedMenu search={search} onRun={onChange} onManage={onManageSaved} />
            <SortMenu search={search} onChange={onChange} />
          </span>
        </div>
        {error ? (
          <Message icon={TriangleAlert} tone="warning" title="The search did not work" text={error.message}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        ) : rows === null ? (
          slow && <Placeholder />
        ) : rows.length === 0 ? (
          <NoResults text={text} search={search} onChange={onChange} onFormer={onFormer} />
        ) : (
          <FileTable
            ref={tableRef}
            rows={rows}
            text={text}
            more={more}
            selected={selected}
            order={{ sort: query.sort, descending: query.descending }}
            onOrder={(order) => onChange({ order })}
            onSelect={select}
            onOpen={(file) => void actions.open(file)}
            onReveal={(file) => void actions.reveal(file)}
            onDoubleClick={(file) => void (doubleClick === "reveal" ? actions.reveal(file) : actions.open(file))}
            onMenu={(file, at) => setMenu({ file, at })}
            onEnd={loadMore}
          />
        )}
      </div>
      {showPane && selected && (
        <Details
          key={selected.id}
          file={selected}
          onLookInside={onLookInside}
          onClose={narrow ? () => onOverlay(false) : undefined}
        />
      )}
      {menu && (
        <Menu
          label={menu.file.name}
          at={menu.at}
          onClose={() => setMenu(null)}
          groups={[
            [
              { label: "Open", icon: ExternalLink, keys: "Enter", onSelect: () => void actions.open(menu.file) },
              {
                label: "Show in folder",
                icon: FolderOpen,
                keys: show("reveal"),
                onSelect: () => void actions.reveal(menu.file),
              },
              { label: "Copy path", icon: Copy, onSelect: () => void actions.copyPath(menu.file) },
              {
                label: "Tags, collections and note…",
                icon: Tag,
                onSelect: () => showDialog({ name: "grouping", file: menu.file }),
              },
              { label: "Details", icon: Info, onSelect: showDetails },
            ],
          ]}
        />
      )}
    </div>
  );
}

function NoResults({ text, search, onChange, onFormer }: { text: string } & Pick<ListProps, "search" | "onChange" | "onFormer">) {
  const { jobs } = useAppState();
  const filtered = hasFilters(search);
  const scanning = jobs.some((job) => job.state === "running");
  const title = text.trim() ? `No files match “${text.trim()}”` : filtered ? "No files match these filters" : "No files yet";
  const advice = filtered
    ? "Check the spelling or clear the filters."
    : text.trim()
      ? "Check the spelling or try fewer letters."
      : "Files appear here once a scan has found them.";
  return (
    <Message icon={FileSearchIcon} title={title} text={scanning ? `${advice} A scan is still running.` : advice}>
      {filtered && <Button onClick={() => onChange(NO_FILTERS)}>Clear filters</Button>}
      {text.trim() !== "" && <Button onClick={() => onFormer(text.trim())}>Where did my file go?</Button>}
    </Message>
  );
}

function Placeholder() {
  return (
    <output className="placeholder" aria-label="Loading">
      {[70, 52, 64, 45, 58].map((width) => (
        <span key={width} style={{ width: `${width}%` }} />
      ))}
    </output>
  );
}
