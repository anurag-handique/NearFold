import {
  ChartLine,
  ChartPie,
  Clock,
  Copy,
  File,
  Files,
  Folder,
  HardDrive,
  LayoutGrid,
  Layers,
  Lightbulb,
  ListOrdered,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { useMemo, useState } from "react";
import { useApp, useAppState, useFormats, type StorageView } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { FileRow, Page } from "../../bridge/types";
import { Button, Message, Panel, Segments } from "../../shared/controls";
import { FILE_TYPES, FileIcon } from "../../shared/file-types";
import { formatCount, formatDate, formatSize } from "../../shared/format";
import { Filters } from "../files/Filters";
import { NEW_SEARCH, NO_FILTERS, hasFilters, toQuery, type FileSearch } from "../files/query";
import { useAddFolder } from "../use-add-folder";
import { useAnswer } from "../use-answer";
import { Compare, type Pair } from "./Compare";
import { Bars } from "./Bars";
import { Duplicates } from "./Duplicates";
import { History } from "./History";
import { OldAndEmpty } from "./OldAndEmpty";
import { Similar } from "./Similar";
import { Versions } from "./Versions";
import { SpaceMap } from "./SpaceMap";
import { Suggestions } from "./Suggestions";
import { typeColors } from "../../shared/type-colors";
import { byFolder, byType } from "./uses";

const VIEWS = [
  ["types", "By type", ChartPie],
  ["map", "Map", LayoutGrid],
  ["largest", "Largest files", ListOrdered],
  ["duplicates", "Duplicates", Copy],
  ["similar", "Similar", Files],
  ["versions", "Versions", Layers],
  ["old", "Old and empty", Clock],
  ["suggestions", "Suggestions", Lightbulb],
  ["history", "History", ChartLine],
] satisfies [StorageView, string, LucideIcon][];

type StorageProps = { view: StorageView; onView(view: StorageView): void };

export function Storage({ view, onView }: StorageProps) {
  const { roots } = useAppState();
  const addFolder = useAddFolder();
  const [pair, setPair] = useState<Pair | null>(null);
  if ((view === "similar" || view === "versions") && pair) {
    return <Compare key={`${pair.left} ${pair.right}`} pair={pair} onClose={() => setPair(null)} />;
  }
  return (
    <div className="page storage">
      <h1>
        <ChartPie className="icon" aria-hidden />
        Storage
      </h1>
      <div className="storage-body">
        <div className="storage-nav">
          <Segments
            label="Storage view"
            value={view}
            choices={VIEWS}
            onChange={(next) => onView(next as StorageView)}
          />
        </div>
        <div className="storage-view">
          {roots.length === 0 ? (
            <Panel>
              <Message icon={HardDrive} title="No folders added" text="Add a folder to see what uses space.">
                <Button look="main" onClick={addFolder}>
                  Add folders
                </Button>
              </Message>
            </Panel>
          ) : (
            <>
              {view === "types" && <Types />}
              {view === "map" && <SpaceMap />}
              {view === "largest" && <Largest />}
              {view === "duplicates" && <Duplicates />}
              {view === "similar" && <Similar onCompare={setPair} />}
              {view === "versions" && <Versions onCompare={setPair} />}
              {view === "old" && <OldAndEmpty />}
              {view === "suggestions" && <Suggestions />}
              {view === "history" && <History />}
            </>
          )}
        </div>
      </div>
    </div>
  );
}

export function Unreadable({ problem, onRetry }: { problem: string; onRetry(): void }) {
  return (
    <Panel>
      <Message icon={TriangleAlert} tone="warning" title="This could not be read" text={problem}>
        <Button onClick={onRetry}>Try again</Button>
      </Message>
    </Panel>
  );
}

const askStorage = (core: Core) => core.getStorageSummary();

function Types() {
  const { answer, problem, retry } = useAnswer(askStorage);
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Adding up sizes…</p>;
  if (answer.files === 0) {
    return (
      <Panel>
        <Message icon={HardDrive} title="Nothing to add up yet" text="Scan your folders to see what uses space." />
      </Panel>
    );
  }
  const drives = answer.byDrive.map(({ name, capacity, connected, files, bytes }) => ({
    key: name,
    label: capacity === null ? name : `${name} (${formatSize(capacity)})`,
    note: connected ? undefined : "Not connected",
    files,
    bytes,
    icon: HardDrive,
  }));
  const types = byType(answer).map((use) => ({
    ...use,
    icon: FILE_TYPES.find(({ id }) => id === use.key)?.icon ?? File,
  }));
  const colors = typeColors(types.map(({ key }) => key));
  // Where each part of the ring ends, in percent.
  const ends = types.map(
    (_, at) => (types.slice(0, at + 1).reduce((sum, use) => sum + use.bytes, 0) / Math.max(1, answer.bytes)) * 100,
  );
  const slices = types.map(({ key }, at) => `${colors.get(key)} ${ends[at - 1] ?? 0}% ${ends[at]}%`);
  return (
    <>
      <p className="muted">
        {`${formatSize(answer.bytes)} in ${formatCount(answer.files, "file")}. These are file sizes added up; the space they take on the drive can differ.`}
        {answer.cloudBytes > 0 && ` ${formatSize(answer.cloudBytes)} of it is only in the cloud.`}
      </p>
      <div className="storage-types">
        <div
          aria-hidden
          className="storage-donut"
          style={{
            background: `conic-gradient(${slices.join(", ")}, var(--chart-rest) 0)`,
          }}
        >
          <strong>{formatSize(answer.bytes)}</strong>
        </div>
        <Panel title="By type">
          <Bars uses={types} colors={colors} />
        </Panel>
      </div>
      <div className="columns">
        <Panel title="By folder">
          <Bars uses={byFolder(answer).map((use) => ({ ...use, icon: Folder }))} />
        </Panel>
        <Panel title="By drive">
          <Bars uses={drives} />
        </Panel>
      </div>
    </>
  );
}

const LARGEST = 100;

function Largest() {
  const [search, setSearch] = useState<FileSearch>(NEW_SEARCH);
  const change = (next: Partial<FileSearch>) => setSearch({ ...search, ...next });
  return (
    <>
      <div className="filters">
        <Filters search={search} onChange={change} />
      </div>
      <LargestList search={search} onClear={() => change(NO_FILTERS)} />
    </>
  );
}

function LargestList({ search, onClear }: { search: FileSearch; onClear(): void }) {
  const { store } = useApp();
  const formats = useFormats();
  const ask = useMemo(() => {
    const query = { ...toQuery(search, "size"), limit: LARGEST };
    return (core: Core): Promise<Page<FileRow>> => core.searchFiles(query);
  }, [search]);
  const { answer, problem, retry } = useAnswer(ask);
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Looking for the largest files…</p>;
  if (answer.items.length === 0 && hasFilters(search)) {
    return (
      <Panel>
        <Message icon={HardDrive} title="No files match these filters" text="Change or clear the filters.">
          <Button onClick={onClear}>Clear filters</Button>
        </Message>
      </Panel>
    );
  }
  if (answer.items.length === 0) {
    return (
      <Panel>
        <Message icon={HardDrive} title="No files yet" text="Scan your folders to see the largest files." />
      </Panel>
    );
  }
  return (
    <>
      <p className="muted">
        {answer.nextCursor ? `The ${LARGEST} largest${hasFilters(search) ? " matching" : ""} files. ` : ""}
        Neofile does not say that a large file is safe to delete.
      </p>
      <table className="list list-largest">
        <thead>
          <tr>
            <th scope="col">Name</th>
            <th scope="col">Folder</th>
            <th scope="col" className="end">
              Size
            </th>
            <th scope="col" className="end">
              Modified
            </th>
            <th scope="col">
              <span className="hidden">Actions</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {answer.items.map((file) => (
            <tr key={file.id}>
              <td>
                <span className="cell-name" title={file.name}>
                  <FileIcon extension={file.extension} />
                  <span className="cut">{file.name}</span>
                </span>
              </td>
              <td className="muted cut" title={file.displayFolder}>
                <span className="folder-short">{file.displayFolder}</span>
              </td>
              <td className="end">{formatSize(file.size)}</td>
              <td className="end">{formatDate(file.modifiedMs, formats)}</td>
              <td className="end">
                {file.missing ? (
                  <span className="small muted">Not connected</span>
                ) : (
                  <Button
                    look="link"
                    aria-label={`Show ${file.name} in folder`}
                    onClick={() => void store.attempt(() => store.core.revealFile(file.id))}
                  >
                    Show in folder
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}
