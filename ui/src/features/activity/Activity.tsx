import { Activity as ActivityIcon, CircleCheck, CircleSlash, Clock, FileDown, LoaderCircle, Pause, Play, TriangleAlert, type LucideIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { toAppError } from "../../bridge/core";
import type { ScanError, ScanJob } from "../../bridge/types";
import { useApp, useAppState, useFormats, useSetting, type ActivityView } from "../../app/context";
import { isActive, isOpen, openJobs } from "../../app/store";
import { Button, Line, Message, Panel, Progress, Segments, Status } from "../../shared/controls";
import { capitalise, formatCount, formatNumber, formatWhen } from "../../shared/format";
import { lastPart } from "../../shared/paths";
import { Changes } from "../organise/Changes";
import { heldText, skipReason } from "../scan-text";
import { Alerts } from "./Alerts";
import { findAlerts } from "./find-alerts";

/** A job in the list. Moves have a list of their own. */
type Finished = ScanJob & { kind: Exclude<ScanJob["kind"], "moves"> };

const STATES: Record<ScanJob["state"], { icon: LucideIcon; verb: string; note?: string }> = {
  queued: { icon: Clock, verb: "Scan" },
  running: { icon: LoaderCircle, verb: "Scanning" },
  paused: { icon: Pause, verb: "Paused while scanning" },
  completed: { icon: CircleCheck, verb: "Scanned" },
  cancelled: { icon: CircleSlash, verb: "Cancelled while scanning", note: "What it found was kept." },
  failed: { icon: TriangleAlert, verb: "Could not finish scanning", note: "Older entries were kept." },
  interrupted: { icon: TriangleAlert, verb: "Stopped while scanning", note: "Scan again to finish." },
};

/** What a job did, as a sentence without its end. */
function told(job: ScanJob, path: string): string {
  if (job.kind === "scan") return `${STATES[job.state].verb} ${path}`;
  if (job.kind === "texts") {
    return {
      queued: "Read documents",
      running: "Reading documents",
      paused: "Reading documents is paused",
      completed: "Read new and changed documents",
      cancelled: "Cancelled reading documents",
      failed: "Could not finish reading documents",
      interrupted: "Stopped while reading documents",
    }[job.state];
  }
  if (job.kind === "meaning") {
    return {
      queued: "Prepare search by meaning",
      running: "Preparing search by meaning",
      paused: "Preparing search by meaning is paused",
      completed: "Prepared new and changed documents for search by meaning",
      cancelled: "Cancelled preparing search by meaning",
      failed: "Could not finish preparing search by meaning",
      interrupted: "Stopped while preparing search by meaning",
    }[job.state];
  }
  if (job.kind === "moves") return `${job.state === "queued" ? "Move files in" : "Moving files in"} ${path}`;
  return {
    queued: "Find exact copies",
    running: "Finding exact copies",
    paused: "Finding copies is paused",
    completed: "Looked for exact copies",
    cancelled: "Cancelled finding copies",
    failed: "Could not finish finding copies",
    interrupted: "Stopped while finding copies",
  }[job.state];
}

const CONTINUES = "Starting it again goes on from there.";

/** Skipped items of a job, in words. */
const SKIPPED = {
  scan: "Skipped items are not in search results unless an older entry exists.",
  copies: "These files were not compared. They can still be found by searching.",
  meaning: "These documents can’t be found by meaning yet.",
  texts: "The text of these files can’t be searched. Their names still can.",
};

type ActivityProps = { view: ActivityView; onView(view: ActivityView): void };

export function Activity({ view, onView }: ActivityProps) {
  const { showDialog } = useApp();
  const { roots, jobs, organise } = useAppState();
  const alerts = findAlerts(roots, jobs);
  const pathOf = (job: ScanJob) =>
    roots.find((root) => root.id === job.rootId)?.displayPath ?? "a folder that was removed";
  const views: [ActivityView, string][] = [
    ["history", "History"],
    ["alerts", alerts.length > 0 ? `Alerts (${formatNumber(alerts.length)})` : "Alerts"],
  ];
  if (organise) views.splice(1, 0, ["changes", "Changes"]);
  return (
    <div className="page">
      <div className="spread">
        <h1>Activity</h1>
        <div className="buttons">
          <Button small icon={FileDown} onClick={() => showDialog({ name: "exportData", activityOnly: true })}>
            Export log
          </Button>
          <Segments label="Activity view" value={view} choices={views} onChange={(next) => onView(next as ActivityView)} />
        </div>
      </div>
      {view === "history" && <History pathOf={pathOf} />}
      {view === "changes" && <Changes />}
      {view === "alerts" && <Alerts alerts={alerts} />}
    </div>
  );
}

/**
 * All jobs in one list, newest first, and what the chosen one skipped. A job that runs has its row already, and keeps it when it
 * ends, so that nothing below moves.
 */
function History({ pathOf }: { pathOf(job: ScanJob): string }) {
  const { store, openSettings } = useApp();
  const mode = useSetting("performance.mode");
  const { jobs: every, olderJobs } = useAppState();
  // Finished moves are listed with their files and a way back.
  const jobs = every.filter((job): job is Finished => !isOpen(job) && job.kind !== "moves");
  const open = openJobs(every);
  const formats = useFormats();
  const [chosen, setChosen] = useState<number | null>(null);
  // Until the person picks a scan, show the newest one that skipped something.
  const selected = jobs.find((job) => job.id === chosen) ?? jobs.find((job) => job.errors > 0) ?? jobs[0];

  return (
    <>
      {!selected && open.length === 0 ? (
        <Panel>
          <Message icon={ActivityIcon} title="No scans yet" text="Scans and anything they skipped are listed here." />
        </Panel>
      ) : (
        <>
          <div className="panel jobs">
            {open.length > 0 && <Open jobs={open.toReversed()} pathOf={pathOf} />}
            {jobs.map((job) => {
              const { icon: Icon, note } = STATES[job.state];
              const after = job.kind === "scan" || !note ? note : CONTINUES;
              return (
                <button
                  key={job.id}
                  type="button"
                  className="line"
                  aria-pressed={job.id === selected?.id}
                  onClick={() => setChosen(job.id)}
                >
                  <Icon className="icon icon-large" aria-hidden />
                  <span className="line-text">
                    <span className="path">{told(job, pathOf(job))}</span>
                    <span className="small muted">
                      {`${capitalise(formatWhen(job.startedMs, formats))}. ${formatCount(job.filesSeen, "file")} checked. ${job.automatic ? "Started by the schedule. " : ""}${after ?? ""}`}
                    </span>
                  </span>
                  {job.errors > 0 ? (
                    <Status tone="warning">{formatCount(job.errors, "item")} skipped</Status>
                  ) : (
                    <Status tone="plain">Nothing skipped</Status>
                  )}
                </button>
              );
            })}
            {olderJobs && (
              <div className="line">
                <Button small onClick={() => void store.loadOlderJobs()}>
                  Show older activity
                </Button>
              </div>
            )}
          </div>
          {mode.supported && (
            <p className="small muted">
              Performance mode: {mode.choices.find(([value]) => value === mode.value)?.[1]}.{" "}
              <Button look="link" onClick={() => openSettings("performance")}>
                Change
              </Button>
            </p>
          )}
          {selected && <Skipped key={selected.id} job={selected} path={pathOf(selected)} />}
        </>
      )}
    </>
  );
}

/** What runs now, and above it what starts after it. */
function Open({ jobs, pathOf }: { jobs: readonly ScanJob[]; pathOf(job: ScanJob): string }) {
  const { store } = useApp();
  return (
    <section aria-label="Running and waiting">
        {jobs.map((job) => {
          const title = told(job, pathOf(job));
          const paused = job.state === "paused";
          const total = job.filesTotal;
          const seen = total
            ? `${formatNumber(job.filesSeen)} of ${formatCount(total, "file")}`
            : `${formatCount(job.filesSeen, "file")} checked`;
          return (
            <div key={job.id} className="open-job">
              <Line
                icon={STATES[job.state].icon}
                title={<span className="path">{title}</span>}
                detail={isActive(job) ? [heldText(job), seen].filter(Boolean).join(". ") : "Waiting for the job before it"}
              >
                {isActive(job) && (
                  <Button small icon={paused ? Play : Pause} onClick={() => void store.pauseOrResume()}>
                    {paused ? "Resume" : "Pause"}
                  </Button>
                )}
                <Button small aria-label={`Cancel: ${title}`} onClick={() => void store.cancel([job])}>
                  Cancel
                </Button>
              </Line>
              {isActive(job) && (
                <Progress label={title} paused={paused} share={total ? job.filesSeen / total : undefined} figure={total ? `${Math.floor(Math.min(job.filesSeen / total, 1) * 100)}%` : undefined} />
              )}
            </div>
          );
        })}
    </section>
  );
}

function Skipped({ job, path }: { job: Finished; path: string }) {
  const { store } = useApp();
  const [items, setItems] = useState<readonly ScanError[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tries, setTries] = useState(0);
  const { id, errors } = job;

  useEffect(() => {
    if (errors === 0) return;
    let current = true;
    store.core.listScanErrors(id).then(
      (page) => {
        if (!current) return;
        setItems(page.items);
        setNext(page.nextCursor);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(toAppError(error).message),
    );
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- `tries` runs it again on purpose
  }, [store, id, errors, tries]);

  const more = (cursor: string) =>
    store.attempt(async () => {
      const page = await store.core.listScanErrors(id, cursor);
      setItems((before) => [...before, ...page.items]);
      setNext(page.nextCursor);
    });

  if (errors === 0) return null;
  const scan = job.kind === "scan";
  const name = scan ? lastPart(path) : job.kind === "copies" ? "the check for copies" : "documents";
  const again = {
    scan: () => store.scan([job.rootId]),
    copies: () => store.findCopies(),
    texts: () => store.readDocuments(),
    meaning: () => store.prepareMeaning(),
  }[job.kind];
  const separator = path.includes("/") ? "/" : "\\";
  return (
    <section aria-labelledby="skipped">
      <h2 id="skipped">Skipped in {name}</h2>
      <p className="muted">
        {SKIPPED[job.kind]}
      </p>
      {problem ? (
        <Panel>
          <Message icon={TriangleAlert} tone="warning" title="The list could not be read" text={problem}>
            <Button onClick={() => setTries(tries + 1)}>Try again</Button>
          </Message>
        </Panel>
      ) : (
        <table className="skipped">
          <thead>
            <tr>
              <th scope="col">Item</th>
              <th scope="col">Reason</th>
              <th scope="col">What you can do</th>
            </tr>
          </thead>
          <tbody>
            {items.map((item) => {
              const [reason, advice] = skipReason(item.reason);
              return (
                <tr key={item.id}>
                  <td className="path">{!scan ? item.path : item.path ? item.path.replaceAll("/", separator) : path}</td>
                  <td>{reason}</td>
                  <td className="muted">{advice}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <div className="buttons">
        {next && (
          <Button onClick={() => void more(next)}>Show more</Button>
        )}
        <Button onClick={() => void again()}>
          {scan ? `Scan ${name} again` : job.kind === "copies" ? "Check for copies again" : "Read documents again"}
        </Button>
      </div>
    </section>
  );
}
