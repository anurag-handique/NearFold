import { ChevronDown, ChevronRight, Clock, Copy, CopyCheck, Pause, Play, RefreshCw } from "lucide-react";
import { useCallback, useState } from "react";
import { useApp, useAppState, useFormats } from "../../app/context";
import { isActive, isOpen } from "../../app/store";
import type { Core } from "../../bridge/core";
import type { CopyRow, DuplicateGroup, DuplicateSummary, Page, ScanJob } from "../../bridge/types";
import { Button, Line, Message, Panel, Progress } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatDateTime, formatNumber, formatSize, formatWhen } from "../../shared/format";
import { joinPath } from "../../shared/paths";
import { heldText } from "../scan-text";
import { useAnswer } from "../use-answer";
import { Unreadable } from "./Storage";

const askCopies = async (core: Core): Promise<[DuplicateSummary, Page<DuplicateGroup>]> => [
  await core.getDuplicateSummary(),
  await core.listDuplicateGroups(),
];

export function Duplicates() {
  const { store } = useApp();
  const { jobs, roots } = useAppState();
  const formats = useFormats();
  const { answer, problem, retry } = useAnswer(askCopies);
  const open = jobs.filter(isOpen);
  const job = open.find((each) => each.kind === "copies");
  if (job) return <Finding job={job} />;
  if (problem) return <Unreadable problem={problem} onRetry={retry} />;
  if (!answer) return <p className="muted">Reading the list of copies…</p>;

  const [summary, first] = answer;
  const last = jobs.find((each) => each.kind === "copies");
  const unfinished = last !== undefined && last.state !== "completed";
  const scanned = roots.some((root) => root.files > 0);
  const find = (label: string, main = false) => (
    <Button
      look={main ? "main" : "normal"}
      icon={main ? undefined : RefreshCw}
      disabled={!scanned}
      onClick={() => void store.findCopies()}
    >
      {label}
    </Button>
  );
  const waits = open.length > 0 ? "It starts when the scan has finished." : undefined;

  if (summary.checkedMs === null && summary.groups === 0) {
    return (
      <Panel>
        <Message
          icon={Copy}
          title={unfinished ? "The check for copies did not finish" : "Find exact copies"}
          text={
            !scanned
              ? "Scan your folders first."
              : `${
                  unfinished
                    ? "Go on to continue where it stopped."
                    : "Neofile reads files of the same size on this PC and compares their contents. It changes nothing and can take a while."
                } ${waits ?? ""}`
          }
        >
          {find(unfinished ? "Go on" : "Find copies", true)}
        </Message>
      </Panel>
    );
  }

  const checked = summary.checkedMs === null ? "" : `Checked ${formatWhen(summary.checkedMs, formats)}. `;
  const state = unfinished
    ? "The last check did not finish, so there may be more copies."
    : summary.outdated
      ? "Files were added or changed since, so there may be more copies."
      : "Empty files and files only in the cloud are left out.";
  const away =
    summary.notConnected > 0 ? ` ${formatCount(summary.notConnected, "folder")} not connected and left out.` : "";
  return (
    <>
      <p>
        {summary.groups > 0
          ? `${formatCount(summary.groups, "group")} of exact copies. The extra copies use ${formatSize(summary.extraBytes)}. `
          : ""}
        Neofile never deletes files; open a location to decide yourself.
      </p>
      <Panel>
        <Line
          icon={unfinished || summary.outdated ? RefreshCw : CopyCheck}
          title={`${checked}${state}${away}`}
          detail={waits}
        >
          {find("Check again")}
        </Line>
      </Panel>
      {summary.groups === 0 ? (
        <Panel>
          <Message
            icon={CopyCheck}
            title="No exact copies found"
            text="No two files in your folders have the same contents."
          />
        </Panel>
      ) : (
        // A fresh list starts at its first page again.
        <Groups key={`${summary.checkedMs} ${summary.groups} ${summary.extraBytes}`} first={first} />
      )}
    </>
  );
}

function Finding({ job }: { job: ScanJob }) {
  const { store } = useApp();
  const paused = job.state === "paused";
  const total = job.filesTotal;
  if (!isActive(job)) {
    return (
      <Panel>
        <Message icon={Clock} title="Waiting to find copies" text="It starts when the scan has finished.">
          <Button onClick={() => void store.cancel([job])}>Cancel</Button>
        </Message>
      </Panel>
    );
  }
  return (
    <Panel>
      <div className="scan">
        <div>
          <h2>{paused ? (heldText(job) ?? "Finding copies is paused") : "Finding exact copies"}</h2>
          <p className="muted">
            {total === null
              ? "Listing files of the same size. "
              : `${formatNumber(job.filesSeen)} of ${formatCount(total, "file")} compared, ${formatSize(job.bytesSeen)} read. `}
            {job.errors > 0 && `${formatCount(job.errors, "item")} skipped. `}
            You can keep searching while this runs.
          </p>
        </div>
        <div className="buttons">
          <Button icon={paused ? Play : Pause} onClick={() => void store.pauseOrResume()}>
            {paused ? "Resume" : "Pause"}
          </Button>
          <Button onClick={() => void store.cancel([job])}>Cancel</Button>
        </div>
      </div>
      <Progress label="Finding exact copies" paused={paused} share={total ? job.filesSeen / total : undefined} />
    </Panel>
  );
}

function Groups({ first }: { first: Page<DuplicateGroup> }) {
  const { store } = useApp();
  const [groups, setGroups] = useState(first.items);
  const [next, setNext] = useState(first.nextCursor);
  const [open, setOpen] = useState<number | null>(null);
  const more = (cursor: string) =>
    store.attempt(async () => {
      const page = await store.core.listDuplicateGroups(cursor);
      setGroups((before) => [...before, ...page.items]);
      setNext(page.nextCursor);
    });
  return (
    <>
      <table className="list list-copies">
        <thead>
          <tr>
            <th scope="col">File</th>
            <th scope="col" className="end">
              Copies
            </th>
            <th scope="col" className="end">
              Each
            </th>
            <th scope="col" className="end" aria-sort="descending">
              Extra space
            </th>
          </tr>
        </thead>
        {groups.map((group) => {
          const shown = group.fileId === open;
          const Arrow = shown ? ChevronDown : ChevronRight;
          return (
            <tbody key={group.fileId}>
              <tr>
                <td>
                  <button
                    type="button"
                    className="cell-name"
                    title={group.name}
                    aria-expanded={shown}
                    onClick={() => setOpen(shown ? null : group.fileId)}
                  >
                    <Arrow className="icon" aria-hidden />
                    <FileIcon extension={group.extension} />
                    <span className="cut">{group.name}</span>
                  </button>
                </td>
                <td className="end">{group.copies}</td>
                <td className="end">{formatSize(group.size)}</td>
                <td className="end">{formatSize(group.extraBytes)}</td>
              </tr>
              {shown && (
                <tr>
                  <td colSpan={4}>
                    <Places fileId={group.fileId} />
                  </td>
                </tr>
              )}
            </tbody>
          );
        })}
      </table>
      {next && (
        <div className="buttons">
          <Button onClick={() => void more(next)}>Show more</Button>
        </div>
      )}
    </>
  );
}

function Places({ fileId }: { fileId: number }) {
  const { store } = useApp();
  const formats = useFormats();
  const ask = useCallback((core: Core) => core.listCopies(fileId), [fileId]);
  const { answer, problem, retry } = useAnswer(ask);
  const [later, setLater] = useState<Page<CopyRow> | null>(null);
  if (problem) {
    return (
      <p className="places muted" role="alert">
        {problem}{" "}
        <Button look="link" onClick={retry}>
          Try again
        </Button>
      </p>
    );
  }
  if (!answer) return <p className="places muted">Reading the locations…</p>;
  const next = later ? later.nextCursor : answer.nextCursor;
  const more = (cursor: string) =>
    store.attempt(async () => {
      const page = await store.core.listCopies(fileId, cursor);
      setLater((before) => ({
        items: [...(before?.items ?? []), ...page.items],
        nextCursor: page.nextCursor,
      }));
    });
  return (
    <ul className="places">
      {[...answer.items, ...(later?.items ?? [])].map((copy) => {
        const path = joinPath(copy.displayFolder, copy.name);
        return (
          <li key={copy.id}>
            <span className="line-text">
              <span className="path">{path}</span>
              <span className="small muted">
                {`Modified ${formatDateTime(copy.modifiedMs, formats)}`}
                {copy.sameFile && ". Another name of a file listed above, so it uses no extra space"}
              </span>
            </span>
            <Button
              look="link"
              aria-label={`Show ${path} in folder`}
              onClick={() => void store.attempt(() => store.core.revealFile(copy.id))}
            >
              Show in folder
            </Button>
          </li>
        );
      })}
      {next && (
        <li>
          <Button small onClick={() => void more(next)}>
            Show more
          </Button>
        </li>
      )}
    </ul>
  );
}
