import { CircleCheck, Copy, Files, FileSearch, FileText, Folder, FolderOpen, HardDrive, Pause, Play, Plus, RefreshCw, TriangleAlert, Unplug, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useApp, useAppState, useFormats } from "../../app/context";
import { openJobs } from "../../app/store";
import type { Core } from "../../bridge/core";
import type { Root, ScanJob, StorageSummary } from "../../bridge/types";
import { Button, Line, Message, Panel, Progress, Status } from "../../shared/controls";
import { formatCount, formatNumber, formatSize, formatWhen, signed, signedSize } from "../../shared/format";
import { joinPath, lastPart } from "../../shared/paths";
import { Row, askRecent } from "../recent/Recent";
import { JOB_NAMES, folderDetail, folderStatus, heldText } from "../scan-text";
import { ICONS } from "../storage/Suggestions";
import { useAddFolder } from "../use-add-folder";
import { useAnswer } from "../use-answer";
import { Ages, Changes, Drives, SpaceOverTime, Types, lineOf } from "./Graphs";
import { Share } from "./charts";
import { growthOf, since, sum, type Growth } from "./growth";
import "./overview.css";

const askStorage = (core: Core) => core.getStorageSummary();
const askHistory = (core: Core) => core.getStorageHistory();
const askDates = (core: Core) => core.getFileDates();
const askCopies = (core: Core) => core.getDuplicateSummary();
const askSuggestions = (core: Core) => core.listSuggestions();
const SHOWN = 3;

export function Overview() {
  const { roots, jobs } = useAppState();
  const addFolder = useAddFolder();
  if (roots.length === 0) {
    return (
      <div className="page">
        <h1>Overview</h1>
        <Panel>
          <Message icon={FolderOpen} title="No folders added" text="Add a folder to start searching.">
            <Button look="main" onClick={addFolder}>
              Add folder
            </Button>
          </Message>
        </Panel>
      </div>
    );
  }
  const working = openJobs(jobs).length > 0;
  const scanned = roots.some(({ lastScanMs }) => lastScanMs !== null);
  return (
    <div className="page overview">
      <Head idle={!working && scanned} onAdd={addFolder} />
      {working ? <JobPanel /> : !scanned && <FirstScan />}
      <Contents />
    </div>
  );
}

/** Whether all is well, and the two things that can be done about it. */
function Head({ idle, onAdd }: { idle: boolean; onAdd(): void }) {
  const { store } = useApp();
  const { roots } = useAppState();
  return (
    <div className="spread overview-head">
      <div>
        <h1>Overview</h1>
        {idle && <Health />}
      </div>
      <div className="buttons">
        <Button icon={Plus} onClick={onAdd}>
          Add folder
        </Button>
        {idle && (
          <Button icon={RefreshCw} onClick={() => void store.scan(roots.map((root) => root.id))}>
            Scan now
          </Button>
        )}
      </div>
    </div>
  );
}

/** What the newest scan of each folder skipped. */
function skippedBy(roots: readonly Root[], jobs: readonly ScanJob[]): number {
  return sum(roots.map(({ id }) => jobs.find((job) => job.kind === "scan" && job.rootId === id)?.errors ?? 0));
}

function Health() {
  const { openActivity } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  const behind = roots.filter((root) => folderStatus(root, jobs).tone !== "good").length;
  const skipped = skippedBy(roots, jobs);
  const last = Math.max(...roots.map((root) => root.lastScanMs ?? 0));
  const Icon = behind ? TriangleAlert : CircleCheck;
  return (
    <p className="health muted" data-tone={behind ? "warning" : "good"}>
      <Icon className="icon" aria-hidden />
      <span>
        {behind ? `${formatCount(behind, "folder is", "folders are")} not up to date. ` : "Everything is up to date. "}
        {`Last scan ${formatWhen(last, formats)}. `}
        {skipped > 0 && (
          <>
            {`${formatCount(skipped, "item was", "items were")} skipped. `}
            <Button look="link" onClick={() => openActivity("history")}>
              See why
            </Button>
          </>
        )}
      </span>
    </p>
  );
}

function FirstScan() {
  const { store } = useApp();
  const { roots } = useAppState();
  return (
    <Panel>
      <div className="scan">
        <div>
          <h2>Your folders have not been scanned yet</h2>
          <p className="muted">Scan them to start searching.</p>
        </div>
        <Button icon={RefreshCw} onClick={() => void store.scan(roots.map((root) => root.id))}>
          Scan now
        </Button>
      </div>
    </Panel>
  );
}

function JobPanel() {
  const { store } = useApp();
  const { roots, jobs } = useAppState();
  const open = openJobs(jobs);
  const job = open[0];
  if (!job) return null;
  const folder = roots.find((root) => root.id === job.rootId);
  const scan = job.kind === "scan";
  const name = folder ? lastPart(folder.displayPath) : "folder";
  const paused = job.state === "paused";
  const doing = scan || job.kind === "moves" ? `${JOB_NAMES[job.kind].doing} ${name}` : JOB_NAMES[job.kind].doing;
  return (
    <Panel>
      <div className="scan">
        <div>
          <h2>{!paused ? doing : heldText(job) ?? (scan ? `Paused while scanning ${name}` : JOB_NAMES[job.kind].paused)}</h2>
          <p className="muted">
            {formatCount(job.filesSeen, "file")} checked. {job.errors > 0 && `${formatCount(job.errors, "item")} skipped. `}
            {open.length > 1 && `${formatCount(open.length - 1, "more job")} waiting. `}
            You can keep searching while this runs.
          </p>
        </div>
        <div className="buttons">
          <Button icon={paused ? Play : Pause} onClick={() => void store.pauseOrResume()}>
            {paused ? "Resume" : "Pause"}
          </Button>
          <Button onClick={() => void store.cancel(open)}>{open.length > 1 ? "Cancel all" : "Cancel"}</Button>
        </div>
      </div>
      <Progress label={doing} paused={paused} share={job.filesTotal ? job.filesSeen / job.filesTotal : undefined} />
      <p className="scan-folder small muted">{folder && (job.currentFolder ? joinPath(folder.displayPath, job.currentFolder) : folder.displayPath)}</p>
    </Panel>
  );
}

/** Each part asks for its own numbers, so that one that fails or is slow does not hold up the others. */
function Contents() {
  const { roots } = useAppState();
  const storage = useAnswer(askStorage);
  const history = useAnswer(askHistory, true);
  const dates = useAnswer(askDates, true);
  const growth = growthOf(history.answer, roots);
  if (storage.answer?.files === 0) return <Folders storage={storage.answer} growth={growth} />;
  return (
    <>
      <Tiles storage={storage.answer} problem={storage.problem} growth={growth} />
      {history.answer && !lineOf(history.answer) ? (
        <div className="overview-row overview-plain">
          <Types {...storage} />
          <SpaceOverTime {...history} />
        </div>
      ) : (
        <div className="overview-row overview-wide">
          <SpaceOverTime {...history} />
          <Types {...storage} />
        </div>
      )}
      <div className="overview-row overview-three">
        <Changes {...dates} />
        <Ages {...dates} />
        <Drives {...storage} />
      </div>
      <Folders storage={storage.answer} growth={growth} />
      <div className="overview-row">
        <Suggested />
        <Recent />
      </div>
    </>
  );
}

type TileProps = { icon: LucideIcon; label: string; value: string; detail: string; onClick(): void; children?: ReactNode };

function Tile({ icon: Icon, label, value, detail, onClick, children }: TileProps) {
  return (
    <button type="button" className="panel tile" onClick={onClick}>
      <span className="tile-label muted">
        <Icon className="icon" aria-hidden />
        {label}
      </span>
      <span className="tile-value">{value}</span>
      <span className="small muted">{detail}</span>
      {children}
    </button>
  );
}

function Tiles({ storage, problem, growth }: { storage: StorageSummary | null; problem: string | null; growth: Growth[] }) {
  const { go, openStorage, openSearch } = useApp();
  const { roots, texts } = useAppState();
  const formats = useFormats();
  const { answer: copies, problem: noCopies } = useAnswer(askCopies, true);
  const waiting = problem ? "Could not be read" : "Adding up…";
  const folders = `In ${formatCount(roots.length, "folder")}`;
  const change = (of: "files" | "bytes", text: (amount: number) => string) => {
    if (growth.length === 0) return folders;
    const amount = sum(growth.map((each) => each[of]));
    const time = since(Math.min(...growth.map(({ fromMs }) => fromMs)), formats);
    return amount === 0 ? `No change ${time}` : `${signed(amount, text(Math.abs(amount)))} ${time}`;
  };
  const documents = texts ? texts.read + texts.problems : 0;
  return (
    <div className="tiles">
      <Tile
        icon={Files}
        label="Files"
        value={storage ? formatNumber(storage.files) : "–"}
        detail={storage ? change("files", formatNumber) : waiting}
        onClick={() => go("files")}
      />
      <Tile
        icon={HardDrive}
        label="Space used"
        value={storage ? formatSize(storage.bytes) : "–"}
        detail={storage ? change("bytes", formatSize) : waiting}
        onClick={() => openStorage("types")}
      />
      <Tile
        icon={Copy}
        label="Extra copies"
        value={!copies ? "–" : copies.checkedMs === null ? "Not checked" : formatSize(copies.extraBytes)}
        detail={
          !copies
            ? noCopies
              ? "Could not be read"
              : "Adding up…"
            : copies.checkedMs === null
              ? "Look for files with the same contents"
              : `${formatCount(copies.groups, "group")} of the same file${copies.outdated ? ", before the latest changes" : ""}`
        }
        onClick={() => openStorage("duplicates")}
      />
      {texts && (
        <Tile
          icon={FileSearch}
          label="Searchable documents"
          value={formatNumber(texts.read)}
          detail={documents > 0 ? `of ${formatCount(documents, "document")} looked at` : "No document has been read yet"}
          onClick={() => openSearch({ text: "", inside: true })}
        >
          {documents > 0 && <Share share={texts.read / documents} />}
        </Tile>
      )}
    </div>
  );
}

function Folders({ storage, growth }: { storage: StorageSummary | null; growth: Growth[] }) {
  const { showDialog } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  return (
    <Panel title="Folders">
      {roots.map((root) => {
        const status = folderStatus(root, jobs);
        const change = growth.find(({ rootId }) => rootId === root.id);
        return (
          <Line
            key={root.id}
            icon={root.status === "unavailable" ? Unplug : Folder}
            title={<span className="path">{root.displayPath}</span>}
            detail={folderDetail(root, formats, storage?.byRoot.find((use) => use.rootId === root.id)?.bytes)}
          >
            {change && (
              <span className="growth">
                <span>{change.bytes === 0 ? "No change" : signedSize(change.bytes)}</span>
                <span className="small muted">{since(change.fromMs, formats)}</span>
              </span>
            )}
            <Status tone={status.tone}>{status.text}</Status>
            <Button
              look="link"
              aria-label={`Manage ${root.displayPath}`}
              onClick={() => showDialog({ name: "manage", rootId: root.id })}
            >
              Manage
            </Button>
          </Line>
        );
      })}
    </Panel>
  );
}

function Suggested() {
  const { openStorage } = useApp();
  const { answer, problem } = useAnswer(askSuggestions, true);
  return (
    <Panel
      title="Worth a look"
      action={
        <Button look="link" onClick={() => openStorage("suggestions")}>
          All suggestions
        </Button>
      }
    >
      {!answer || answer.length === 0 ? (
        <p className="panel-text buttons muted">{problem ?? (answer ? "Nothing to suggest now." : "Looking for suggestions…")}</p>
      ) : (
        answer.slice(0, SHOWN).map((each) => (
          <Line
            key={each.kind === "backup" ? `backup ${each.folder}` : each.kind}
            icon={ICONS[each.kind]}
            title={each.title}
            detail={`${formatCount(each.files, "file")}, ${formatSize(each.bytes)}. ${each.reason}`}
          >
            <Button
              look="link"
              aria-label={`Review: ${each.title}`}
              onClick={() => openStorage(each.kind === "extraCopies" ? "duplicates" : "suggestions")}
            >
              Review
            </Button>
          </Line>
        ))
      )}
    </Panel>
  );
}

function Recent() {
  const { openRecent } = useApp();
  const { answer, problem } = useAnswer(askRecent, true);
  const files = answer?.groups.flatMap((group) => group.files).slice(0, SHOWN) ?? [];
  return (
    <Panel
      title="Recent files"
      action={
        <Button look="link" aria-label="See all recent files" onClick={openRecent}>
          See all
        </Button>
      }
    >
      {files.length === 0 ? (
        <p className="panel-text buttons muted">{problem ?? (answer ? "Nothing in the past 30 days." : "Reading the list…")}</p>
      ) : (
        files.map((each) => <Row key={each.file.id} recent={each} icon={FileText} />)
      )}
    </Panel>
  );
}
