import { ChevronRight, CircleCheck, FileText, Folder, Pause, Play, RefreshCw, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { OVERVIEW_PARTS, shownOf } from "../../shared/arrange";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import { isOpen, openJobs } from "../../app/store";
import { hasTitleBar } from "../../app/TitleBar";
import type { Core } from "../../bridge/core";
import type { Root, ScanJob } from "../../bridge/types";
import { Button, Panel, Progress } from "../../shared/controls";
import { formatCount, formatSize, formatWhen } from "../../shared/format";
import { lastPart } from "../../shared/paths";
import { PRODUCT_NAME } from "../../shared/product";
import { Promises } from "../onboarding/Onboarding";
import { KINDS, askRecent } from "../recent/Recent";
import { JOB_NAMES, folderStatus, heldText } from "../scan-text";
import { ICONS } from "../storage/Suggestions";
import { useAddFolder } from "../use-add-folder";
import { useAnswer } from "../use-answer";
import { useFileActions } from "../files/use-file-actions";
import { AskLine } from "./AskLine";
import { ComingUp } from "./ComingUp";
import { Item } from "./Item";
import { Space } from "./Space";
import { Pies } from "./Pies";
import { Stage } from "./Stage";
import "./overview.css";

const askSuggestions = (core: Core) => core.listSuggestions();
const SHOWN = 3;
const RECENT_SHOWN = 5;

/** `empty` shows, for development, what somebody without folders sees. */
export function Overview({ empty = false }: { empty?: boolean }) {
  const { roots, jobs } = useAppState();
  const addFolder = useAddFolder();
  if (roots.length === 0 || empty) {
    return (
      // Someone who removed every folder starts again here. Welcome is only for a new person.
      <Stage>
        <h1>Choose the folders to search</h1>
        <p className="muted">{`No folders are selected. ${PRODUCT_NAME} accesses only the folders you approve.`}</p>
        <Promises />
        <Button look="main" icon={Folder} onClick={addFolder}>
          Add folders
        </Button>
      </Stage>
    );
  }
  return (
    <div className="page overview">
      <Head job={openJobs(jobs)[0]} onAdd={addFolder} />
      {/* Each part asks for its own numbers, so that one that fails or is slow does not hold up the others. */}
      <Parts />
    </div>
  );
}

const PARTS = { space: Space, ask: AskLine, pies: Pies, dates: ComingUp, suggested: Suggested, recent: Recent };
/** Parts of the same row stand side by side when they follow each other. */
const ROWS: Record<keyof typeof PARTS, string> = { space: "space", ask: "ask", pies: "ask", dates: "lists", suggested: "lists", recent: "lists" };

/** What the person wants to see, in their order. */
function Parts() {
  const shown = shownOf(useSetting("appearance.overviewParts").value, OVERVIEW_PARTS);
  const rows: { row: string; ids: (keyof typeof PARTS)[] }[] = [];
  for (const id of shown) {
    const last = rows.at(-1);
    if (last && last.row === ROWS[id]) last.ids.push(id);
    else rows.push({ row: ROWS[id], ids: [id] });
  }
  return rows.map(({ row, ids }) => {
    const parts = ids.map((id) => {
      const Part = PARTS[id];
      return <Part key={id} />;
    });
    return row === "space" ? (
      parts
    ) : (
      <div key={ids.join(" ")} className={`overview-${row}`}>
        {parts}
      </div>
    );
  });
}

/** Whether all is well or what is being done. Both take the same room, so that nothing below moves when a scan starts or ends. */
function Head({ job, onAdd }: { job: ScanJob | undefined; onAdd(): void }) {
  const { store } = useApp();
  const { roots } = useAppState();
  const scanned = roots.some(({ lastScanMs }) => lastScanMs !== null);
  const paused = job?.state === "paused";
  return (
    <div className="spread overview-head">
      <div>
        <h1>Overview</h1>
        {job ? <Working job={job} /> : scanned ? <Health /> : <p className="muted">Your folders have not been scanned yet. Scan them to start searching.</p>}
      </div>
      {!hasTitleBar() && (
        <div className="buttons">
          <Button icon={Folder} onClick={onAdd}>
            Add folders
          </Button>
          {job ? (
            <Button icon={paused ? Play : Pause} onClick={() => void store.pauseOrResume()}>
              {paused ? "Resume" : "Pause"}
            </Button>
          ) : (
            <Button icon={RefreshCw} onClick={() => void store.scan(roots.map((root) => root.id))}>
              Scan now
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

/** What the newest scan of each folder skipped. */
function skippedBy(roots: readonly Root[], jobs: readonly ScanJob[]): number {
  return roots.reduce((all, { id }) => all + (jobs.find((job) => job.kind === "scan" && job.rootId === id)?.errors ?? 0), 0);
}

function Health() {
  const { openActivity, openSettings } = useApp();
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
        {behind > 0 && (
          <>
            <Button look="link" onClick={() => openSettings("folders")}>
              See folders
            </Button>{" "}
          </>
        )}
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

/** How far a job is, from 0 to 1, or undefined when nothing tells. */
function shareOf(job: ScanJob, folder: Root | undefined): number | undefined {
  if (job.filesTotal) return Math.min(1, job.filesSeen / job.filesTotal);
  // A scan does not know its total until it ends. A folder scanned before has its last count to go by, so the
  // share is marked "about" and stops short of the end. A first scan has nothing to go by.
  const before = job.kind === "scan" && folder && folder.lastScanMs !== null ? folder.files : 0;
  return before ? Math.min(0.99, job.filesSeen / before) : undefined;
}

/** One line and one thin bar for all jobs of a kind that run after each other, so that the bar does not start again for every folder. */
function Working({ job }: { job: ScanJob }) {
  const { store } = useApp();
  const { roots, jobs } = useAppState();
  const open = openJobs(jobs);
  const [first] = useState(() => Math.min(...open.map(({ id }) => id)));
  const batch = jobs.filter(({ id, kind }) => id >= first && kind === job.kind);
  const ended = batch.filter((each) => !isOpen(each)).length;
  const folder = roots.find((root) => root.id === job.rootId);
  const own = shareOf(job, folder);
  const share = own === undefined ? undefined : (ended + own) / batch.length;
  const paused = job.state === "paused";
  const name = folder ? lastPart(folder.displayPath) : "folder";
  const named = job.kind === "scan" || job.kind === "moves";
  const doing = named ? `${JOB_NAMES[job.kind].doing} ${name}` : JOB_NAMES[job.kind].doing;
  const stopped = heldText(job) ?? (job.kind === "scan" ? `Paused while scanning ${name}` : JOB_NAMES[job.kind].paused);
  // An estimate says that it is one.
  const percent = share === undefined ? undefined : `${job.filesTotal ? "" : "about "}${Math.floor(share * 100)}%`;
  const checked = batch.reduce((all, { filesSeen }) => all + filesSeen, 0);
  return (
    <>
      <p className="health muted">
        <RefreshCw className="icon turning" data-paused={paused || undefined} aria-hidden />
        <span>
          <span className="working">{`${paused ? stopped : doing}. `}</span>
          {`${formatCount(checked, "file")} checked${open.length > 1 ? `, ${formatCount(open.length - 1, "more job")} waiting` : ""}. `}
          <Button look="link" onClick={() => void store.cancel(open)}>
            {open.length > 1 ? "Cancel all" : "Cancel"}
          </Button>
        </span>
      </p>
      <Progress key={job.kind} label={doing} paused={paused} share={share} figure={percent} />
    </>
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
          <Item
            key={each.kind === "backup" ? `backup ${each.folder}` : each.kind}
            icon={ICONS[each.kind]}
            title={each.title}
            detail={formatCount(each.files, "file")}
            label={`Review: ${each.title}, ${formatCount(each.files, "file")}, ${formatSize(each.bytes)}`}
            onClick={() => openStorage(each.kind === "extraCopies" ? "duplicates" : "suggestions")}
          >
            <strong>{formatSize(each.bytes)}</strong>
            <ChevronRight className="icon" aria-hidden />
          </Item>
        ))
      )}
    </Panel>
  );
}

function Recent() {
  const { openRecent } = useApp();
  const actions = useFileActions();
  const formats = useFormats();
  const { answer, problem } = useAnswer(askRecent, true);
  const files = answer?.groups.flatMap((group) => group.files).slice(0, RECENT_SHOWN) ?? [];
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
        files.map(({ file, kind, atMs }) => {
          const when = `${KINDS[kind]} ${formatWhen(atMs, formats)}`;
          return (
            <Item
              key={file.id}
              icon={FileText}
              title={file.name}
              detail={file.displayFolder}
              label={`Open ${file.name}, in ${file.displayFolder}. ${when}`}
              hint={when}
              onClick={() => void actions.open(file)}
            >
              <span className="small muted item-when">{formatWhen(atMs, formats)}</span>
            </Item>
          );
        })
      )}
    </Panel>
  );
}
