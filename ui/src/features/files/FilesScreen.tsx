import { Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorOf } from "../../bridge/api";
import type { FileRow, PrivacyStatus, Root, ScanJob, SortKey } from "../../bridge/types";
import { Dialog } from "../../shared/Dialog";
import { Mark } from "../../shared/Mark";
import { count } from "../../shared/format";
import { DATES, type Filters, filterQuery, NO_FILTERS, SIZES, TYPES } from "./filters";
import { FolderList } from "./FolderList";
import { Results, type Sorting } from "./Results";
import { ScanBar } from "./ScanBar";
import { SkippedDialog } from "./SkippedDialog";

type Open = { kind: "remove"; root: Root } | { kind: "reset" } | { kind: "skipped"; jobId: number };

const isActive = (job: ScanJob | null) => job?.state === "running" || job?.state === "paused";

export function FilesScreen() {
  const [roots, setRoots] = useState<Root[] | null>(null);
  const [job, setJob] = useState<ScanJob | null>(null);
  const [privacy, setPrivacy] = useState<PrivacyStatus | null>(null);
  const [text, setText] = useState("");
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [sorting, setSorting] = useState<Sorting>({ sort: "relevance", descending: false });
  const [rows, setRows] = useState<FileRow[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [problem, setProblem] = useState<{ code: string; message: string } | null>(null);
  const [open, setOpen] = useState<Open | null>(null);
  const [picking, setPicking] = useState(false);
  // Goes up when files leave the index, so that the results are asked for again.
  const [removals, setRemovals] = useState(0);
  const latest = useRef(0);
  const onFirstPage = useRef(true);
  const box = useRef<HTMLInputElement>(null);

  const fail = useCallback((error: unknown) => setProblem(errorOf(error)), []);

  const refresh = useCallback(async () => {
    try {
      const [newRoots, jobs, status] = await Promise.all([
        api.listRoots(),
        api.listScanJobs(),
        api.getPrivacyStatus(),
      ]);
      setRoots(newRoots);
      setJob(jobs.items[0] ?? null);
      setPrivacy(status);
    } catch (error) {
      setRoots((before) => before ?? []);
      fail(error);
    }
  }, [fail]);

  const search = useCallback(
    async (cursor?: string) => {
      latest.current += 1;
      const mine = latest.current;
      try {
        const query = { text, ...sorting, ...filterQuery(filters, Date.now()) };
        const page = await api.searchFiles(cursor ? { ...query, cursor } : query);
        // A newer search has been sent since; its answer is the one to show.
        if (mine !== latest.current) return;
        onFirstPage.current = !cursor;
        setRows((before) => (cursor ? [...before, ...page.items] : page.items));
        setNext(page.nextCursor);
      } catch (error) {
        if (mine === latest.current) fail(error);
      }
    },
    [text, filters, sorting, fail],
  );

  // oxlint-disable-next-line react/set-state-in-effect -- it sets state only after Rust answers
  useEffect(() => void refresh(), [refresh]);

  const active = isActive(job);
  useEffect(() => {
    if (!active) return undefined;
    const timer = setInterval(() => void refresh(), 500);
    return () => clearInterval(timer);
  }, [active, refresh]);

  // Searches again shortly after typing stops, and when a scan ends.
  const ended = active ? null : `${job?.id} ${job?.state}`;
  const hasRoots = (roots?.length ?? 0) > 0;
  useEffect(() => {
    if (!hasRoots) return undefined;
    const timer = setTimeout(() => void search(), 60);
    return () => clearTimeout(timer);
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the last two only trigger it
  }, [search, hasRoots, ended, removals]);

  // Shows what a scan has found so far, but never takes away rows that were asked for.
  const found = active ? roots?.reduce((sum, root) => sum + root.files, 0) : 0;
  useEffect(() => {
    if (found && onFirstPage.current) void search();
  }, [search, found]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        box.current?.focus();
        box.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  async function run(action: () => Promise<unknown>) {
    setProblem(null);
    try {
      await action();
    } catch (error) {
      fail(error);
    }
    await refresh();
  }

  const addFolder = () =>
    run(async () => {
      setPicking(true);
      try {
        const root = await api.addRoot();
        // With another scan running, the new folder waits for "Scan again".
        if (root && !active) await api.startScan(root.id);
      } finally {
        setPicking(false);
      }
    });

  const sortBy = (sort: SortKey) =>
    setSorting((before) => ({
      sort,
      // Newest and largest first is what people usually want.
      descending: before.sort === sort ? !before.descending : sort !== "name",
    }));

  function resetIndex() {
    setOpen(null);
    void run(async () => {
      await api.resetIndex();
      latest.current += 1;
      setText("");
      setFilters(NO_FILTERS);
      setRows([]);
      setNext(null);
    });
  }

  function removeFolder(root: Root) {
    setOpen(null);
    if (filters.rootId === root.id) setFilters({ ...filters, rootId: "" });
    void run(async () => {
      await api.removeRoot(root.id);
      setRemovals((before) => before + 1);
    });
  }

  if (roots === null) return null;

  const alert = problem && (
    <p className="problem" role="alert">
      <span>{problem.message}</span>
      {problem.code === "INDEX_DAMAGED" && (
        <button type="button" className="danger" onClick={() => setOpen({ kind: "reset" })}>
          Delete index
        </button>
      )}
      <button type="button" className="quiet" onClick={() => setProblem(null)}>
        Dismiss
      </button>
    </p>
  );

  const dialogs = (
    <>
      {open?.kind === "skipped" && (
        <SkippedDialog jobId={open.jobId} onClose={() => setOpen(null)} />
      )}
      {open?.kind === "reset" && (
        <Dialog title="Delete the index?" onClose={() => setOpen(null)}>
          <p>
            Your files stay where they are. Your list of folders and scan history are deleted. You
            will need to add folders and scan again before you can search.
          </p>
          <form method="dialog" className="dialog-buttons">
            <button type="submit">Cancel</button>
            <button type="button" className="danger" onClick={resetIndex}>
              Delete index
            </button>
          </form>
        </Dialog>
      )}
      {open?.kind === "remove" && (
        <Dialog title="Remove this folder from Nearfold?" onClose={() => setOpen(null)}>
          <p className="path">{open.root.displayPath}</p>
          <p>Its files stay where they are. They no longer appear in search.</p>
          <form method="dialog" className="dialog-buttons">
            <button type="submit">Cancel</button>
            <button type="button" className="danger" onClick={() => removeFolder(open.root)}>
              Remove folder
            </button>
          </form>
        </Dialog>
      )}
    </>
  );

  if (!hasRoots) {
    return (
      <main className="start">
        <Mark />
        <h1>Choose a folder to search</h1>
        <p>
          Nearfold lists the names, sizes and dates of the files in it. It does not open or change
          them.
        </p>
        <button type="button" className="primary" disabled={picking} onClick={() => void addFolder()}>
          Choose folder
        </button>
        {alert}
        {dialogs}
      </main>
    );
  }

  const filtered = Object.values(filters).some((value) => value !== "");
  return (
    <div className="files-screen">
      <FolderList
        roots={roots}
        privacy={privacy}
        busy={active || picking}
        onAdd={() => void addFolder()}
        onScan={(root) => void run(() => api.startScan(root.id))}
        onRemove={(root) => setOpen({ kind: "remove", root })}
        onDeleteIndex={() => setOpen({ kind: "reset" })}
      />
      <main className="files">
        <div className="search">
          <Search size={16} strokeWidth={1.75} aria-hidden="true" />
          <input
            ref={box}
            type="search"
            value={text}
            maxLength={256}
            spellCheck={false}
            aria-label="Search files by name or folder"
            placeholder="Search files by name or folder (Ctrl+K)"
            onChange={(event) => setText(event.target.value)}
          />
        </div>
        <div className="filters">
          <select
            aria-label="Type"
            value={filters.type}
            onChange={(event) =>
              setFilters({ ...filters, type: event.target.value as Filters["type"] })
            }
          >
            <option value="">Any type</option>
            {Object.entries(TYPES).map(([key, { label }]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
          <select
            aria-label="Size"
            value={filters.size}
            onChange={(event) =>
              setFilters({ ...filters, size: event.target.value as Filters["size"] })
            }
          >
            <option value="">Any size</option>
            {Object.entries(SIZES).map(([key, { label }]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
          <select
            aria-label="Modified"
            value={filters.date}
            onChange={(event) =>
              setFilters({ ...filters, date: event.target.value as Filters["date"] })
            }
          >
            <option value="">Any date</option>
            {Object.entries(DATES).map(([key, { label }]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
          <select
            aria-label="Folder"
            className="folder-filter"
            value={filters.rootId}
            onChange={(event) =>
              setFilters({
                ...filters,
                rootId: event.target.value === "" ? "" : Number(event.target.value),
              })
            }
          >
            <option value="">All folders</option>
            {roots.map((root) => (
              <option key={root.id} value={root.id}>
                {root.displayPath}
              </option>
            ))}
          </select>
          {filtered && (
            <button type="button" className="quiet" onClick={() => setFilters(NO_FILTERS)}>
              Clear filters
            </button>
          )}
          <output className="muted total">
            {next ? `First ${count(rows.length, "file")}` : count(rows.length, "file")}
          </output>
        </div>
        {alert}
        <div className="results">
          {rows.length > 0 ? (
            <Results rows={rows} sorting={sorting} onSort={sortBy} />
          ) : (
            <p className="muted empty">
              {active ? "Nothing found so far. The scan has not finished." : "No files match."}
            </p>
          )}
          {next && (
            <button type="button" className="more" onClick={() => void search(next)}>
              Show more
            </button>
          )}
        </div>
      </main>
      <ScanBar
        job={job}
        roots={roots}
        onPause={() => job && void run(() => api.pauseScan(job.id))}
        onResume={() => job && void run(() => api.resumeScan(job.id))}
        onCancel={() => job && void run(() => api.cancelScan(job.id))}
        onShowSkipped={() => job && setOpen({ kind: "skipped", jobId: job.id })}
      />
      {dialogs}
    </div>
  );
}
