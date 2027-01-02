import { ArrowRight, FolderTree, TriangleAlert } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useApp, useAppState } from "../../app/context";
import { isOpen } from "../../app/store";
import type { Core } from "../../bridge/core";
import type { MovePlan, PlanItem, SortBy } from "../../bridge/types";
import { Button, Message, Panel, Progress, Segments, Select } from "../../shared/controls";
import { formatCount, formatNumber } from "../../shared/format";
import { lastPart } from "../../shared/paths";
import { useAnswer } from "../use-answer";
import { useChanges } from "./use-changes";
import { useAssistant } from "../ask/use-work";
import { Folders } from "./Folders";
import { Rules } from "./Rules";
import { SORTED, inStyle, moveReason } from "./words";

const askFolders = (core: Core) => core.listLooseFolders();

const CHOICES = [
  ["type", "By type"],
  ["month", "By month"],
] as const;

const SORT = ["sort", "Sort a folder"] as const;
const SUGGEST = ["suggest", "Suggest folders"] as const;
const RULES = ["rules", "Rules"] as const;

/** Moves files after the person approved each one: one folder at a time, or as their rules suggest. */
export function Organise() {
  const [view, setView] = useState("sort");
  const { suggests } = useAssistant();
  const head = (
    <div className="spread storage-head">
      <h1>Organise</h1>
      <Segments label="What to organise" value={view} choices={suggests ? [SORT, SUGGEST, RULES] : [SORT, RULES]} onChange={setView} />
    </div>
  );
  if (view === "suggest" && suggests) return <Folders head={head} />;
  return view !== "rules" ? <Sort head={head} /> : <Rules head={head} />;
}

/** Sorts the files of one folder into folders below it. Nothing moves before the person approves it. */
function Sort({ head }: { head: ReactNode }) {
  const { store } = useApp();
  const [plan, setPlan] = useState<MovePlan | null>(null);
  const [started, setStarted] = useState<number | null>(null);

  if (started !== null) {
    return (
      <Result
        jobId={started}
        onDone={() => {
          setStarted(null);
          setPlan(null);
        }}
      />
    );
  }
  if (plan) {
    return (
      <Preview
        plan={plan}
        onCancel={() => setPlan(null)}
        onApprove={(numbers) =>
          store.attempt(async () => {
            const job = await store.core.approveMoves(plan.id, numbers);
            store.follow(job);
            setStarted(job.id);
          })
        }
      />
    );
  }
  return <Choose head={head} onPlan={setPlan} />;
}

function Choose({ head, onPlan }: { head: ReactNode; onPlan(plan: MovePlan): void }) {
  const { store } = useApp();
  const { answer, problem, retry } = useAnswer(askFolders);
  const [chosen, setChosen] = useState<string | null>(null);
  const [by, setBy] = useState<SortBy>("type");
  const [busy, setBusy] = useState(false);
  const folders = answer ?? [];
  const folder = folders.find((each) => String(each.id) === chosen) ?? folders[0];

  const show = async (folderId: number) => {
    setBusy(true);
    await store.attempt(async () => onPlan(await store.core.planMoves(folderId, by)));
    setBusy(false);
  };

  return (
    <div className="page">
      {head}
      <p className="muted">
        Sorts the files of one folder into folders inside it. You see every move first, and you can undo it later.
      </p>
      {problem ? (
        <Panel>
          <Message icon={TriangleAlert} tone="warning" title="The folders could not be read" text={problem}>
            <Button onClick={retry}>Try again</Button>
          </Message>
        </Panel>
      ) : !answer ? (
        <p className="muted">Reading the folders…</p>
      ) : !folder ? (
        <Panel>
          <Message icon={FolderTree} title="Nothing to organise" text="No scanned folder has two or more files of its own." />
        </Panel>
      ) : (
        <Panel>
          <div className="organise-choice">
            <Select
              label="Folder to organise"
              value={String(folder.id)}
              choices={folders.map((each) => [String(each.id), `${each.displayPath} (${formatCount(each.files, "file")})`])}
              onChange={setChosen}
            />
            <Segments label="Sort files" value={by} choices={CHOICES} onChange={(value) => setBy(value as SortBy)} />
            <Button look="main" busy={busy} disabled={busy} onClick={() => void show(folder.id)}>
              Show the plan
            </Button>
          </div>
          <p className="small muted organise-note">
            {by === "type"
              ? "Into folders such as Documents, Pictures and Audio."
              : "Into folders such as 2025-03, by the date each file was last changed."}{" "}
            Programs, shortcuts, code and unknown types stay where they are.
          </p>
        </Panel>
      )}
    </div>
  );
}

type PreviewProps = {
  /** Above the table, such as what the rules found. */
  title?: string;
  note?(item: PlanItem): string;
  /** Above the table. */
  before?: ReactNode;
  /** Below the table. */
  extra?: ReactNode;
  plan: MovePlan;
  onCancel(): void;
  onApprove(numbers: number[]): Promise<boolean>;
};

export function Preview({ plan, title, note, before, extra, onCancel, onApprove }: PreviewProps) {
  const possible = plan.items.filter((item) => item.problem === null);
  const plain = possible.filter((item) => !item.renamed);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(() => new Set(plain.map((item) => item.number)));
  const [busy, setBusy] = useState(false);
  const name = lastPart(plan.folder);
  const left = possible.filter((item) => item.renamed && !chosen.has(item.number)).length;
  const all = plain.length > 0 && plain.every((item) => chosen.has(item.number));

  const toggle = (item: PlanItem) => {
    const next = new Set(chosen);
    if (!next.delete(item.number)) next.add(item.number);
    setChosen(next);
  };

  if (plan.items.length === 0) {
    return (
      <div className="page">
        <h1>{`Organise ${name}`}</h1>
        <Panel>
          <Message icon={FolderTree} title="Already organised" text="There is nothing to move. The files here are in a suitable folder, or are of a type that Neofile leaves in place.">
            <Button onClick={onCancel}>Back</Button>
          </Message>
        </Panel>
      </div>
    );
  }
  return (
    <div className="page">
      <h1>{title ?? `Organise ${name}`}</h1>
      <p className="muted">Nothing has moved yet. Check each change, then approve.</p>
      {before}
      <table className="skipped plan">
        <thead>
          <tr>
            <th scope="col">
              <input
                type="checkbox"
                aria-label="Move all files that keep their name"
                checked={all}
                disabled={plain.length === 0}
                onChange={() => setChosen(new Set(all ? [] : plain.map((item) => item.number)))}
              />
            </th>
            <th scope="col">Now in {name}</th>
            <th scope="col">New location</th>
            <th scope="col">Note</th>
          </tr>
        </thead>
        <tbody>
          {plan.items.map((item) => (
            <tr key={item.number}>
              <td>
                <input
                  type="checkbox"
                  aria-label={`Move ${item.name}`}
                  checked={chosen.has(item.number)}
                  disabled={item.problem !== null}
                  onChange={() => toggle(item)}
                />
              </td>
              <td className="path">{item.folder ? inStyle(`${item.folder}/${item.name}`, plan.folder) : item.name}</td>
              <td className="path">
                {item.problem === null && (
                  <span className="with-icon">
                    <ArrowRight className="icon" aria-hidden />
                    {inStyle(item.newFolder ? `${item.newFolder}/${item.newName}` : item.newName, plan.folder)}
                  </span>
                )}
              </td>
              <td className={item.renamed || item.problem ? "warning" : "muted"}>
                {item.problem !== null
                  ? moveReason(item.problem)
                  : item.renamed
                    ? "The name is taken there, so it would get a new one"
                    : (note?.(item) ?? "")}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {(left > 0 || plan.more) && (
        <p className="band">
          <TriangleAlert className="icon" aria-hidden />
          <span>
            {left > 0 &&
              `${formatCount(left, "file")} left out because the name is already taken there. Neofile never overwrites. Tick a file to move it under the new name shown. `}
            {plan.more && `Only the first ${formatNumber(plan.items.length)} files are listed. Look again for the rest afterwards.`}
          </span>
        </p>
      )}
      {extra}
      <div className="organise-end">
        <p className="muted">You can undo this from Activity.</p>
        <Button onClick={onCancel}>Cancel</Button>
        <Button
          look="main"
          busy={busy}
          disabled={busy || chosen.size === 0}
          onClick={async () => {
            setBusy(true);
            if (!(await onApprove([...chosen]))) setBusy(false);
          }}
        >
          {`Move ${formatCount(chosen.size, "file")}`}
        </Button>
      </div>
    </div>
  );
}

export function Result({ jobId, onDone }: { jobId: number; onDone(): void }) {
  const { store, openActivity } = useApp();
  const { jobs } = useAppState();
  const { changes } = useChanges();
  const job = jobs.find((each) => each.id === jobId);
  if (job && isOpen(job)) {
    const total = job.filesTotal;
    return (
      <div className="page">
        <h1>Moving files</h1>
        <Panel>
          <div className="scan">
            <p>{total ? `${formatNumber(job.filesSeen)} of ${formatCount(total, "file")} moved` : "Starting"}</p>
            <Button onClick={() => void store.cancel([job])}>Stop</Button>
          </div>
          <Progress label="Moving files" paused={job.state === "paused"} share={total ? job.filesSeen / total : undefined} />
        </Panel>
      </div>
    );
  }
  const change = changes?.[0];
  if (!change || change.state !== "ended") return <p className="muted">Reading the result…</p>;
  return (
    <div className="page">
      <h1>{`${formatCount(change.moved, "file")} moved`}</h1>
      <p>
        {change.kept > 0 && `${formatCount(change.kept, "file")} stayed where they were. Activity shows why. `}
        {change.moved > 0 && `${SORTED[change.by]} in ${change.folder}. You can undo this now, or later from Activity.`}
      </p>
      <div className="buttons">
        {change.moved > 0 && (
          <Button
            onClick={async () => {
              if (await store.undoChange(change.id)) openActivity("changes");
            }}
          >
            Undo
          </Button>
        )}
        <Button look="main" onClick={onDone}>
          Done
        </Button>
      </div>
    </div>
  );
}
