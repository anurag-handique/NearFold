import { Folder, FolderOpen, Pause, Play, Plus, RefreshCw, Unplug } from "lucide-react";
import { useApp, useAppState, useFormats } from "../../app/context";
import { isActive } from "../../app/store";
import { Button, Line, Message, Panel, Progress, Status } from "../../shared/controls";
import { formatCount, formatWhen } from "../../shared/format";
import { joinPath, lastPart } from "../../shared/paths";
import { folderDetail, folderStatus } from "../scan-text";
import { useAddFolder } from "../use-add-folder";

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
          <Folders onAdd={addFolder} />
        </>
      )}
    </div>
  );
}

function ScanPanel() {
  const { store } = useApp();
  const { roots, jobs, waiting } = useAppState();
  const formats = useFormats();
  const job = jobs.find(isActive);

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
  const name = folder ? lastPart(folder.displayPath) : "folder";
  const paused = job.state === "paused";
  return (
    <Panel>
      <div className="scan">
        <div>
          <h2>{paused ? `Paused while scanning ${name}` : `Scanning ${name}`}</h2>
          <p className="muted">
            {formatCount(job.filesSeen, "file")} checked. {job.errors > 0 && `${formatCount(job.errors, "item")} skipped. `}
            {waiting.length > 0 && `${formatCount(waiting.length, "more folder")} waiting. `}
            You can keep searching while this runs.
          </p>
        </div>
        <div className="buttons">
          <Button icon={paused ? Play : Pause} onClick={() => void store.pauseOrResume()}>
            {paused ? "Resume" : "Pause"}
          </Button>
          <Button onClick={() => void store.cancel()}>Cancel</Button>
        </div>
      </div>
      <Progress label={`Scanning ${name}`} paused={paused} />
      <p className="scan-folder small muted">{folder && (job.currentFolder ? joinPath(folder.displayPath, job.currentFolder) : folder.displayPath)}</p>
    </Panel>
  );
}

function Folders({ onAdd }: { onAdd(): void }) {
  const { showDialog } = useApp();
  const { roots, jobs, waiting } = useAppState();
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
        const status = folderStatus(root, jobs, waiting);
        return (
          <Line
            key={root.id}
            icon={root.status === "unavailable" ? Unplug : Folder}
            title={<span className="path">{root.displayPath}</span>}
            detail={folderDetail(root, formats)}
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
