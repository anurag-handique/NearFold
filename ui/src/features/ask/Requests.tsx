import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useApp } from "../../app/context";
import type { MovePlan, RuleFolder } from "../../bridge/types";
import { Button, Select } from "../../shared/controls";
import { Preview, Result } from "../organise/Organise";
import { SummaryView } from "./Summary";
import { useAssistant, useWork } from "./use-work";
import { Working } from "./Working";

const NOTHING: Record<string, string> = {
  change_not_asked: "That would change files, and your request did not clearly ask for it, or suggestions are off in Settings.",
  no_file: "No file was found for this. Use a word from its name.",
};
const NO_FIT = "Nearfold can’t do that. It can find files, answer, summarise, and suggest new names or a folder.";

type RequestsProps = { head: ReactNode; /** Said aloud, so it starts at once. */ spoken: string | null; onAsk(question: string): void };

/** A request in the person's own words. It leads to a search, a text, or a plan to approve. */
export function Requests({ head, spoken, onAsk }: RequestsProps) {
  const { store, openSearch } = useApp();
  const { suggests } = useAssistant();
  const { work, problem, busy, start, drop } = useWork();
  const [text, setText] = useState(spoken ?? "");
  const onAskNow = useRef(onAsk);
  useEffect(() => {
    onAskNow.current = onAsk;
  });
  const [started, setStarted] = useState<number | null>(null);
  const result = work?.result;
  useEffect(() => {
    if (spoken) void start({ kind: "request", text: spoken });
  }, [spoken, start]);
  // Someone who speaks has no hand at the button. Searching and answering change nothing.
  useEffect(() => {
    if (!spoken || !result) return;
    if (result.kind === "findFiles" || result.kind === "findText") {
      openSearch({ text: result.text, inside: result.kind === "findText" });
    } else if (result.kind === "ask") {
      onAskNow.current(result.question);
    }
  }, [spoken, result, openSearch]);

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
  if (result?.kind === "changes") {
    return <Approve plan={result.plan} onCancel={drop} onStarted={setStarted} />;
  }
  return (
    <div className="page ask">
      {head}
      <form
        className="ask-form"
        onSubmit={(event: FormEvent) => {
          event.preventDefault();
          if (text.trim() && !busy) void start({ kind: "request", text });
        }}
      >
        <textarea
          aria-label="Your request"
          placeholder={suggests ? "For example: move the lease to Home" : "For example: find the lease"}
          rows={2}
          maxLength={1000}
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <Button look="main" type="submit" disabled={busy || !text.trim()}>
          Go
        </Button>
      </form>
      <Working work={work} problem={problem} onStop={drop} />
      {(result?.kind === "findFiles" || result?.kind === "findText") && (
        <p>
          {`${result.kind === "findText" ? "Look inside documents" : "Look for files"} with “${result.text}”. `}
          <Button look="main" onClick={() => openSearch({ text: result.text, inside: result.kind === "findText" })}>
            Show results
          </Button>
        </p>
      )}
      {result?.kind === "ask" && (
        <p>
          {"This is a question about what your documents say. "}
          <Button look="main" onClick={() => onAsk(result.question)}>
            Go to questions
          </Button>
        </p>
      )}
      {result?.kind === "summary" && work && <SummaryView summary={result} model={work.model} />}
      {result?.kind === "about" && <p className="answer">{result.text}</p>}
      {result?.kind === "nothing" && <p>{NOTHING[result.why] ?? NO_FIT}</p>}
      {!work && !problem && (
        <p className="muted">
          Name the files with words from their names. Nothing is renamed or moved before you have seen and approved it, and
          nothing can be deleted this way.
        </p>
      )}
      {store.getState().organise && !suggests && (
        <p className="small muted">To let it suggest new names and folders, switch that on under AI in Settings.</p>
      )}
    </div>
  );
}

function Approve({ plan, onCancel, onStarted }: { plan: MovePlan; onCancel(): void; onStarted(jobId: number): void }) {
  const { store } = useApp();
  return (
    <Preview
      title="What would change"
      plan={plan}
      onCancel={onCancel}
      onApprove={(numbers) =>
        store.attempt(async () => {
          const job = await store.core.approveMoves(plan.id, numbers);
          store.follow(job);
          onStarted(job.id);
        })
      }
    />
  );
}

export function FolderSummary({ head }: { head: ReactNode }) {
  const { store } = useApp();
  const { work, problem, busy, start, drop } = useWork();
  const [folders, setFolders] = useState<RuleFolder[]>([]);
  const [chosen, setChosen] = useState("");
  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const all = await store.core.listRuleFolders();
      if (current) setFolders(all);
    });
    return () => {
      current = false;
    };
  }, [store]);
  const folder = folders.find(({ id }) => String(id) === chosen) ?? folders[0];
  return (
    <div className="page ask">
      {head}
      {folder && (
        <div className="rule-form">
          <Select
            label="Folder to summarise"
            value={String(folder.id)}
            choices={folders.map(({ id, displayPath }) => [String(id), displayPath])}
            onChange={setChosen}
          />
          <Button look="main" disabled={busy} onClick={() => void start({ kind: "summariseFolder", folderId: folder.id })}>
            Summarise
          </Button>
        </div>
      )}
      <Working work={work} problem={problem} onStop={drop} />
      {work?.result?.kind === "summary" && <SummaryView summary={work.result} model={work.model} />}
      {!work && !problem && (
        <p className="muted">The newest documents of the folder come first. A large folder can take some minutes, and may be covered only in part.</p>
      )}
    </div>
  );
}
