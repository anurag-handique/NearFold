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
import { useSayFound } from "../../app/found";
import { useApp, useAppState, useKeys, useSetting } from "../../app/context";
import { DetailsSplitter } from "../../app/panel-sizes";
import type { Core } from "../../bridge/core";
import type { FileRow, SearchQuery, Sort } from "../../bridge/types";
import { Button, Message, Panel } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { shownOf } from "../../shared/arrange";
import { Menu, type MenuItem } from "../../shared/Menu";
import { Place } from "../ask/Ask";
import { Recent } from "../recent/Recent";
import { useAnswer } from "../use-answer";
import { useAddFolder } from "../use-add-folder";
import { Archive } from "./Archive";
import { Details } from "./Details";
import { FileTable } from "./FileTable";
import { Filters, SortMenu, ViewMenu, WhereToSearch } from "./Filters";
import { Inside } from "./Inside";
import { NO_FILTERS, hasFilters, toQuery, type FileSearch } from "./query";
import { Saved, SavedMenu } from "./Saved";
import { useFileActions } from "./use-file-actions";
import { useFolderOrder, useSearchChoices } from "./use-list";
import { useResults } from "./use-results";
import { FILE_MENU } from "./view";

type FilesProps = {
  search: FileSearch;
  /** Starts with the recent files. */
  recent: boolean;
  onChange(change: Partial<FileSearch>): void;
  /** The details pane when it opens over the table, in a narrow window. */
  overlay: boolean;
  onOverlay(open: boolean): void;
  tableRef: Ref<HTMLDivElement>;
  /** Another list is beside this one, so the details open over it. */
  split?: boolean;
  /** Where the person is, when there are two lists. */
  active?: boolean;
};

export function Files(props: FilesProps) {
  const { roots, texts, meaning } = useAppState();
  const [open, setOpen] = useState<{ archive?: FileRow; recent?: true; search: FileSearch } | null>(
    props.recent ? { recent: true, search: props.search } : null,
  );
  const addFolder = useAddFolder();
  if (roots.length === 0) {
    return (
      <Message icon={FolderOpen} title="No folders added" text="Add a folder to start searching.">
        <Button look="main" onClick={addFolder}>
          Add folders
        </Button>
      </Message>
    );
  }
  // Another search leaves the archive, the recent files or the list of saved searches.
  if (open?.search === props.search) {
    const close = () => setOpen(null);
    if (open.recent) return <Recent onClose={close} />;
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
  };
  if (texts && meaning && props.search.meaning) return <Inside byMeaning {...list} />;
  return texts && props.search.inside ? <Inside {...list} /> : <Names {...list} />;
}

/** Names that are offered when nothing matches. */
const CLOSE = 8;

export type ListProps = FilesProps & { onLookInside(file: FileRow): void; onManageSaved(): void; onRecent(): void };

function Names({ search: wanted, onChange: change, split = false, active = true, overlay, onOverlay, tableRef, onLookInside, onManageSaved, onRecent }: ListProps) {
  const { store, showDialog } = useApp();
  const sort = useSetting("search.sort").value as Sort;
  const doubleClick = useSetting("general.doubleClick").value;
  const pane = useSetting("appearance.detailsPane");
  const narrow = useNarrow() || split;
  const actions = useFileActions();
  const { show } = useKeys();
  const { search, onChange } = useFolderOrder(wanted, change);
  const choices = useSearchChoices();
  const textByItself = useSetting("preview.text").value === "auto";
  const menuItems = shownOf(useSetting("files.menu").value, FILE_MENU);
  const query = useMemo(() => toQuery(search, sort, choices), [search, sort, choices]);
  const { rows, text, group, more, error, outdated, slow, loadMore, retry } = useResults(query, store.core.searchFiles);
  // A long list is only partly loaded, so the whole number is asked for on its own.
  const askTotal = useCallback(
    (core: Core) => (more && text.trim() ? core.countFiles({ ...query, text }) : Promise.resolve(null)),
    [more, query, text],
  );
  const { answer: total } = useAnswer(askTotal, true);
  const count = more ? total : (rows?.length ?? null);
  useSayFound(
    active && rows && text.trim() && count !== null ? `${formatCount(count, "result")} found for “${text.trim()}”` : "",
  );
  const [selectedId, setSelectedId] = useState<number | null>(null);
  /** The file whose text was asked for with Space. */
  const [peeked, setPeeked] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ file: FileRow; at: { left: number; top: number } } | null>(null);

  const found = rows?.findIndex((row) => row.id === selectedId) ?? -1;
  const selected = rows?.[Math.max(found, 0)];
  const select = useCallback((file: FileRow) => setSelectedId(file.id), []);
  useEffect(() => {
    if (!narrow) onOverlay(false);
  }, [narrow, onOverlay]);

  const showPane = selected !== undefined && (narrow ? overlay && active : pane.value === "on");
  const showDetails = () => (narrow ? onOverlay(true) : pane.set("on"));
  /** Space shows the text of the file, or the whole pane, and hides it again. */
  const peek = () => {
    if (!selected) return;
    if (!showPane) {
      showDetails();
      setPeeked(selected.id);
    } else if (textByItself) {
      if (narrow) onOverlay(false);
      else pane.set("off");
    } else setPeeked(peeked === selected.id ? null : selected.id);
  };
  const fileMenu = (file: FileRow): Record<(typeof FILE_MENU)[number], MenuItem> => ({
    open: { label: "Open", icon: ExternalLink, keys: "Enter", onSelect: () => void actions.open(file) },
    reveal: { label: "Show in folder", icon: FolderOpen, keys: show("reveal"), onSelect: () => void actions.reveal(file) },
    copy: { label: "Copy path", icon: Copy, onSelect: () => void actions.copyPath(file) },
    groups: { label: "Tags, collections and note…", icon: Tag, onSelect: () => showDialog({ name: "grouping", file }) },
    details: { label: "Details", icon: Info, onSelect: showDetails },
  });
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
            <ViewMenu />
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
          <NoResults text={text} query={query} search={search} onChange={onChange} />
        ) : (
          <FileTable
            ref={tableRef}
            rows={rows}
            text={text}
            group={group}
            more={more}
            selected={selected}
            order={{ sort: query.sort, descending: query.descending }}
            onOrder={(order) => onChange({ order })}
            onSelect={select}
            onOpen={(file) => void actions.open(file)}
            onReveal={(file) => void actions.reveal(file)}
            onDoubleClick={(file) => void (doubleClick === "reveal" ? actions.reveal(file) : actions.open(file))}
            onMenu={(file, at) => menuItems.length > 0 && setMenu({ file, at })}
            onPeek={peek}
            onEnd={loadMore}
          />
        )}
      </div>
      {showPane && <DetailsSplitter />}
      {showPane && selected && (
        <Details
          key={selected.id}
          file={selected}
          onLookInside={onLookInside}
          peek={{ on: peeked === selected.id, set: (on) => setPeeked(on ? selected.id : null) }}
          onClose={narrow ? () => onOverlay(false) : undefined}
        />
      )}
      {menu && (
        <Menu
          label={menu.file.name}
          at={menu.at}
          onClose={() => setMenu(null)}
          groups={[menuItems.map((item) => fileMenu(menu.file)[item])]}
        />
      )}
    </div>
  );
}

/** Nothing has this name. What is nearly it, or sounds like it, is offered instead. */
function NoResults({ text, query, search, onChange }: { text: string; query: SearchQuery } & Pick<ListProps, "search" | "onChange">) {
  const askClose = useCallback((core: Core) => (text.trim() ? core.closeNames({ ...query, limit: CLOSE }) : Promise.resolve([])), [query, text]);
  const { answer: close } = useAnswer(askClose, true);
  const { openFormer } = useApp();
  const { jobs } = useAppState();
  const filtered = hasFilters(search);
  const scanning = jobs.some((job) => job.state === "running");
  const title = text.trim() ? `No files match “${text.trim()}”` : filtered ? "No files match these filters" : "No files yet";
  const advice = filtered
    ? "Check the spelling or clear the filters."
    : text.trim()
      ? "Check the spelling or try fewer letters."
      : "Files appear here once a scan has found them.";
  if (close && close.length > 0) {
    return (
      <div className="close-names">
        <h2>{close.length === 1 ? "Did you mean this file?" : "Did you mean one of these?"}</h2>
        <p className="muted">{`No name has exactly “${text.trim()}”.`}</p>
        <Panel>
          {close.map((file) => (
            <Place key={file.id} file={file} place={file.displayFolder} />
          ))}
        </Panel>
      </div>
    );
  }
  return (
    <Message icon={FileSearchIcon} title={title} text={scanning ? `${advice} A scan is still running.` : advice}>
      {filtered && <Button onClick={() => onChange(NO_FILTERS)}>Clear filters</Button>}
      {text.trim() !== "" && <Button onClick={() => openFormer(text.trim())}>Where did my file go?</Button>}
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
