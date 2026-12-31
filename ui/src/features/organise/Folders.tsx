import { FolderTree } from "lucide-react";
import { useState, type FormEvent, type ReactNode } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { AiOutcome, AiWork, SuggestedFolder } from "../../bridge/types";
import { Button, Message, Panel, Select } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { useWork } from "../ask/use-work";
import { Working } from "../ask/Working";
import { useAnswer } from "../use-answer";
import { Preview, Result } from "./Organise";

type Found = Extract<AiOutcome, { kind: "folders" }>;

const askFolders = (core: Core) => core.listLooseFolders();

const LEFT: Record<string, string> = {
  in_use: "open in another program",
  cloud_only: "stored only in the cloud",
  keeps_place: "of a type that keeps its place",
  no_clear_place: "without a clear place",
};

function reason({ matched, word, date }: Found["reasons"][number]): string {
  const parts = [];
  if (matched === "word") parts.push(`Its name or text has “${word}”`);
  if (matched === "category") parts.push(`Looks like: ${word}`);
  if (matched === "type") parts.push(`Type: ${word}`);
  if (date === "text") parts.push("date in the document");
  if (date === "lastChange") parts.push("date of the last change");
  return parts.join(", ");
}

/** Folders for the loose files of one folder, from the person's own words. */
export function Folders({ head }: { head: ReactNode }) {
  const { store } = useApp();
  const { answer } = useAnswer(askFolders);
  const { work, problem, busy, start, drop, setWork } = useWork();
  const [chosen, setChosen] = useState<string | null>(null);
  const [request, setRequest] = useState("");
  const [read, setRead] = useState(true);
  const [started, setStarted] = useState<number | null>(null);
  const folders = answer ?? [];
  const folder = folders.find((each) => String(each.id) === chosen) ?? folders[0];

  if (started !== null) {
    return (
      <Result
        jobId={started}
        onDone={() => {
          setStarted(null);
          drop();
        }}
      />
    );
  }
  if (work?.result?.kind === "folders") {
    const found = work.result;
    return (
      <Preview
        // Another name for a folder makes another plan.
        key={found.plan.id}
        title="Suggested folders"
        plan={found.plan}
        note={(item) => {
          const why = found.reasons[item.number];
          return why ? reason(why) : "";
        }}
        before={<Names work={work} found={found} onChange={setWork} />}
        extra={<Rest found={found} />}
        onCancel={drop}
        onApprove={(numbers) =>
          store.attempt(async () => {
            const job = await store.core.approveMoves(found.plan.id, numbers);
            store.follow(job);
            setStarted(job.id);
          })
        }
      />
    );
  }
  return (
    <div className="page">
      {head}
      <p className="muted">Say how you want a folder sorted. A model on this PC suggests folders, and you decide.</p>
      {!answer ? (
        <p className="muted">Reading the folders…</p>
      ) : !folder ? (
        <Panel>
          <Message icon={FolderTree} title="Nothing to organise" text="No scanned folder has two or more files of its own." />
        </Panel>
      ) : (
        <form
          className="fields rule-fields"
          onSubmit={(event: FormEvent) => {
            event.preventDefault();
            if (request.trim() && !busy) void start({ kind: "folders", folderId: folder.id, request, read });
          }}
        >
          <Select
            label="Folder to organise"
            value={String(folder.id)}
            choices={folders.map((each) => [String(each.id), `${each.displayPath} (${formatCount(each.files, "file")})`])}
            onChange={setChosen}
          />
          <label>
            How to sort it
            <input
              placeholder="By kind of document and year"
              maxLength={300}
              value={request}
              onChange={(event) => setRequest(event.target.value)}
            />
          </label>
          <label className="rule-check">
            <input type="checkbox" checked={read} onChange={(event) => setRead(event.target.checked)} />
            Read up to 40 documents first. Slower, but it can tell an invoice from a letter
          </label>
          <div className="buttons">
            <Button look="main" type="submit" disabled={busy || !request.trim()}>
              Suggest folders
            </Button>
          </div>
        </form>
      )}
      <Working work={work} problem={problem} onStop={drop} />
    </div>
  );
}

function Names({ work, found, onChange }: { work: AiWork; found: Found; onChange(work: AiWork): void }) {
  return (
    <Panel title="Folders">
      <div className="suggested-folders">
        {found.folders.map((folder) => (
          <Name key={`${folder.number} ${folder.name}`} work={work} folder={folder} onChange={onChange} />
        ))}
      </div>
    </Panel>
  );
}

function Name({ work, folder, onChange }: { work: AiWork; folder: SuggestedFolder; onChange(work: AiWork): void }) {
  const { store } = useApp();
  const [name, setName] = useState(folder.name);
  const keep = () => {
    if (name.trim() === folder.name) return;
    void store
      .attempt(async () => onChange(await store.core.renameSuggestedFolder(work.id, folder.number, name)))
      .then((done) => done || setName(folder.name));
  };
  return (
    <form
      className="rule-form"
      onSubmit={(event) => {
        event.preventDefault();
        keep();
      }}
    >
      <input aria-label={`Name of the folder ${folder.path}`} maxLength={60} value={name} onChange={(event) => setName(event.target.value)} />
      <Button small type="submit" disabled={name.trim() === "" || name.trim() === folder.name}>
        Rename
      </Button>
      <span className="small muted">{`${formatCount(folder.files, "file")}, ${folder.exists ? "is there already" : "new"}`}</span>
    </form>
  );
}

function Rest({ found }: { found: Found }) {
  return (
    <>
      {found.left.length > 0 && (
        <details>
          <summary>{`${formatCount(found.left.length, "file")} left where they are`}</summary>
          <ul className="small">
            {found.left.map(({ name, why }) => (
              <li key={name}>{`${name}, ${LEFT[why] ?? "left alone"}`}</li>
            ))}
          </ul>
        </details>
      )}
      <p className="small muted">
        {`${formatCount(found.read, "document")} read for this. The other files were judged by name, type and date. `}
        {found.more && "Only the first 500 files of the folder were looked at. "}
        The suggestion can be wrong.
      </p>
    </>
  );
}
