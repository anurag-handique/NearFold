import { Folder, FolderOpen, Pause, Play, Plus, RefreshCw, Unplug } from "lucide-react";
import { useApp, useAppState, useFormats } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { StorageSummary } from "../../bridge/types";
import { openJobs } from "../../app/store";
import { Button, Line, Message, Panel, Progress, Status } from "../../shared/controls";
import { formatCount, formatSize, formatWhen } from "../../shared/format";
import { joinPath, lastPart } from "../../shared/paths";
import { JOB_NAMES, folderDetail, folderStatus, heldText } from "../scan-text";
import { Bars } from "../storage/Bars";
import { byType } from "../storage/uses";
import { useAddFolder } from "../use-add-folder";
import { useAnswer } from "../use-answer";

const askStorage = (core: Core) => core.getStorageSummary();
const TYPES_SHOWN = 5;

export function Overview() {
  const { roots } = useAppState();
  const addFolder = useAddFolder();
  return (
    <div className="page">
      <h1>Overview</h1>
      {roots.length === 0 ? (
        <Panel>
          <Message icon={FolderOpen} title="No folders added" text="Add a folder to start searching.">
            <Button look="main" onClick={addFolder}>
              Add folder
            </Button>
          </Message>
        </Panel>
      ) : (
        <>
          <ScanPanel />
          <Contents onAdd={addFolder} />
        </>
      )}
    </div>
  );
}

/** The two panels share one answer about storage. Without it, the folders are still shown. */
function Contents({ onAdd }: { onAdd(): void }) {
  const { answer } = useAnswer(askStorage);
  return (
    <>
      {answer && answer.files > 0 && <Space storage={answer} />}
      <Folders onAdd={onAdd} storage={answer} />
    </>
  );
}

function Space({ storage }: { storage: StorageSummary }) {
  const { openStorage } = useApp();
  return (
    <Panel
      title="What uses space"
      action={
        <Button look="link" onClick={() => openStorage("types")}>
          Open Storage
        </Button>
      }
    >
      <p className="panel-text muted">{`${formatSize(storage.bytes)} in your folders`}</p>
      <Bars uses={byType(storage).slice(0, TYPES_SHOWN)} />
    </Panel>
  );
}

function ScanPanel() {
  const { store } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  const open = openJobs(jobs);
  const job = open[0];

  if (!job) {
    const last = Math.max(...roots.map((root) => root.lastScanMs ?? 0));
    return (
      <Panel>
        <div className="scan">
          <div>
            <h2>{last ? "No scan is running" : "Your folders have not been scanned yet"}</h2>
            <p className="muted">
              {last ? `Last scan finished ${formatWhen(last, formats)}.` : "Scan them to start searching."}
            </p>
          </div>
          <Button icon={RefreshCw} onClick={() => void store.scan(roots.map((root) => root.id))}>
            Scan now
          </Button>
        </div>
      </Panel>
    );
  }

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

function Folders({ onAdd, storage }: { onAdd(): void; storage: StorageSummary | null }) {
  const { showDialog } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  return (
    <Panel
      title="Folders"
      action={
        <Button small icon={Plus} onClick={onAdd}>
          Add folder
        </Button>
      }
    >
      {roots.map((root) => {
        const status = folderStatus(root, jobs);
        return (
          <Line
            key={root.id}
            icon={root.status === "unavailable" ? Unplug : Folder}
            title={<span className="path">{root.displayPath}</span>}
            detail={folderDetail(root, formats, storage?.byRoot.find((use) => use.rootId === root.id)?.bytes)}
          >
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
