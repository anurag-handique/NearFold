import { useEffect, useRef, useState, type ReactNode } from "react";
import { TriangleAlert } from "lucide-react";
import { useApp } from "../../app/context";
import type { AiOutcome, AiTask, FileRow, MovePlan, RuleFolder } from "../../bridge/types";
import { Button, Select } from "../../shared/controls";
import { Preview, Result } from "../organise/Organise";
import { formatCount } from "../../shared/format";
import { Mark } from "../../shared/Mark";
import { Written } from "../../shared/Written";
import { Composer } from "./Composer";
import { TurnActions } from "./TurnActions";
import { useFollow } from "./use-follow";
import { keepPage, pageOf } from "./history";
import { Greeting } from "./Greeting";
import { SummaryView } from "./Summary";
import { useAssistant, useWork } from "./use-work";
import { Working } from "./Working";

const NOTHING: Record<string, string> = {
  change_not_asked: "That would change files, and your request did not clearly ask for it, or suggestions are off in Settings.",
  changes_off: "I can do that once it is allowed. Switch on suggestions for names and folders in Settings, under AI.",
  unclear_change: "I can move and rename files, but I did not understand which file or where. Say it like this: “move the lease to a new folder named Home”.",
  no_folder: "Where should it go? Say it with the folder, for example “move the lease to a new folder named Home”.",
  bad_name: "A file can’t have that name. Leave out marks such as / : * ? and keep the type of the file.",
  no_file: "I found no file for this in your folders. Say a word from its name.",
};
const NO_FIT = "That is beyond what I can do. I can find files, answer questions from your documents, summarise a file or a folder, and rename or move files after you approve.";

type RequestsProps = { modes: ReactNode; /** The column of conversations, as beside every chat. */ side: ReactNode; /** Said aloud, so it starts at once. */ spoken: string | null; summarise?: boolean; onAsk(question: string): void; /** Back to the chat, when a change is done. */ onChat(): void; /** The chosen file, which every request is about. */ file: FileRow | null; onFile(file: FileRow | null): void };

/** What was answered in words, to copy or share. */
function wordsOf(result: AiOutcome | null | undefined): string | null {
  if (result?.kind === "about") return result.text;
  if (result?.kind === "nothing") return NOTHING[result.why] ?? NO_FIT;
  if (result?.kind !== "summary" || result.points.length === 0) return null;
  const points = result.points.map(({ text, source }, at) => `${at + 1}. ${text} [${source}]`);
  return [result.title, "", ...points, "", "Sources:", ...result.sources.map(({ number, file }) => `[${number}] ${file.name}`)].join("\n");
}

/** A request in the person's own words. It leads to a search, a text, or a plan to approve. */
export function Requests({ modes, side, spoken, summarise = false, onAsk, onChat, file, onFile }: RequestsProps) {
  const { store, openSearch } = useApp();
  const { suggests } = useAssistant();
  const { work, problem, busy, start, drop, setWork } = useWork({ stays: true });
  const [text, setText] = useState("");
  /** What was said or written last, shown as the person's side of the chat. */
  const [mine, setMine] = useState(() => spoken ?? pageOf(store).mine);
  const [stopped, setStopped] = useState(false);
  // What was asked for before leaving this screen went on, and is shown again.
  useEffect(() => {
    const before = pageOf(store).work;
    if (spoken || before === null) return;
    store.core.getAiWork().then(
      (now) => now?.id === before && setWork(now),
      () => undefined,
    );
  }, [store, spoken, setWork]);
  useEffect(() => {
    keepPage(store, work ? { mine, work: work.id } : { mine });
  }, [store, mine, work]);
  const stop = () => {
    setStopped(true);
    keepPage(store, { work: null });
    drop();
  };
  const onAskNow = useRef(onAsk);
  const said = useRef(mine);
  useEffect(() => {
    onAskNow.current = onAsk;
    said.current = mine;
  });
  /** What the person chose so far for the request that is shown. */
  const picked = useRef<{ aboutId?: number; fileIds?: number[]; folderId?: number }>({});
  const pick = (choice: { fileIds?: number[]; folderId?: number }) => {
    picked.current = { ...picked.current, ...choice };
    void start({ kind: "request", text: mine, ...picked.current });
  };
  const [started, setStarted] = useState<number | null>(null);
  const follow = useFollow(`${mine} ${busy}`);
  const result = work?.result;
  /** The same request, about the chosen file if there is one. */
  const taskFor = (request: string): AiTask => {
    picked.current = file ? { aboutId: file.id } : {};
    return summarise && file && request === spoken ? { kind: "summariseFiles", fileIds: [file.id] } : { kind: "request", text: request, ...picked.current };
  };
  const first = useRef(taskFor);
  useEffect(() => {
    if (spoken) void start(first.current(spoken));
  }, [spoken, start]);
  // Someone who speaks has no hand at the button. Searching and answering change nothing.
  useEffect(() => {
    if (!spoken || !result) return;
    if (result.kind === "findText") {
      openSearch({ text: result.text, inside: true });
    } else if (result.kind === "findFiles") {
      // The chat lists them, and one can be chosen there.
      onAskNow.current(said.current);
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
          onFile(null);
          onChat();
        }}
      />
    );
  }
  if (result?.kind === "changes") {
    return <Approve {...result} onCancel={drop} onStarted={setStarted} />;
  }
  const box = (
    <Composer
      label="Your request"
      placeholder={suggests ? "For example: move the lease to Home" : "For example: find the lease"}
      text={text}
      onText={setText}
      onSend={() => {
        setMine(text);
        setText("");
        setStopped(false);
        void start(taskFor(text));
      }}
      file={file}
      onLeaveFile={() => onFile(null)}
      send="Go"
      busy={busy}
      onStop={busy ? stop : undefined}
    >
      {modes}
    </Composer>
  );
  const fresh = !work && !problem && !mine;
  const answer = (
    <>
      {stopped && !work && <p className="muted">Response stopped. Nothing was changed.</p>}
      <Working work={work} problem={problem} />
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
          {"This is a question. "}
          <Button look="main" onClick={() => onAsk(result.question)}>
            Go to questions
          </Button>
        </p>
      )}
      {result?.kind === "summary" && work && <SummaryView summary={result} model={work.model} />}
      {result?.kind === "which" && <Choose which={result} onPick={pick} />}
      {result?.kind === "about" && <Written text={result.text} />}
      {result?.kind === "nothing" && <p>{NOTHING[result.why] ?? NO_FIT}</p>}
    </>
  );
  const notes = (
    <>
      <p className="chat-caution">
        Name the files with words from their names. Nothing is renamed or moved before you have seen and approved it, and
        nothing can be deleted this way.
      </p>
      {store.getState().organise && !suggests && (
        <p className="small muted">To let it suggest new names and folders, switch that on under AI in Settings.</p>
      )}
    </>
  );
  return (
    <div className="ask-layout">
      <div className={fresh ? "chat chat-start" : "chat"}>
        <h1 className="visually-hidden">Ask</h1>
        {fresh ? (
          <>
            <Greeting line="What should I do?" />
            {box}
            {notes}
          </>
        ) : (
          <>
            <div ref={follow} className="chat-talk">
              <section className="ask-result" aria-label="Answer">
                {mine && <h2 className="chat-mine">{mine}</h2>}
                {mine && <TurnActions of="request" text={mine} onEdit={() => setText(mine)} />}
                <span className="reply-mark" data-busy={busy || undefined}>
                  <Mark />
                </span>
                {answer}
                {wordsOf(result) && <TurnActions of="answer" text={wordsOf(result)!} />}
              </section>
            </div>
            <div className="chat-foot">{box}</div>
          </>
        )}
      </div>
      {side}
    </div>
  );
}

/** Several files or folders fit the person's words. */
function Choose({ which, onPick }: { which: Extract<AiOutcome, { kind: "which" }>; onPick(choice: { fileIds?: number[]; folderId?: number }): void }) {
  const { files, folders, more } = which;
  return (
    <>
      <p>
        {files.length > 0 ? `${formatCount(files.length, "file")} fit. Which one do you mean?` : "Several folders have this name. Which one do you mean?"}
        {more && " There are more than these, so a longer name helps."}
      </p>
      <ul className="choices">
        {files.map((file) => (
          <li key={file.id}>
            <button type="button" onClick={() => onPick({ fileIds: [file.id] })}>
              <strong>{file.name}</strong>
              <span className="muted">{file.displayFolder}</span>
            </button>
          </li>
        ))}
        {folders.map(({ id, path }) => (
          <li key={id}>
            <button type="button" onClick={() => onPick({ folderId: id })}>
              <span>{path}</span>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

type ApproveProps = { plan: MovePlan; newFolder: string | null; needed: boolean; onCancel(): void; onStarted(jobId: number): void };

function Approve({ plan, newFolder, needed, onCancel, onStarted }: ApproveProps) {
  const { store } = useApp();
  return (
    <Preview
      title="What would change"
      plan={plan}
      before={
        <>
          {newFolder && <p>{`A new folder named “${newFolder}” will be made.`}</p>}
          {needed && (
            <p className="band">
              <TriangleAlert className="icon" aria-hidden />
              <span>A program or a project may look for this file where it is now, and stop working after the change.</span>
            </p>
          )}
        </>
      }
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

export function FolderSummary({ head, onAsk }: { head: ReactNode; /** A question about the folder, which goes on in the chat. */ onAsk(folder: string, question: string): void }) {
  const { store } = useApp();
  const { work, problem, busy, start, drop, setWork } = useWork({ stays: true });
  const [folders, setFolders] = useState<RuleFolder[]>([]);
  const [chosen, setChosen] = useState("");
  const [question, setQuestion] = useState("");
  /** The folder that was sent, shown as the person's side of the chat. */
  const [sent, setSent] = useState<RuleFolder | null>(null);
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
  const summarise = (which: RuleFolder) => {
    setSent(which);
    void start({ kind: "summariseFolder", folderId: which.id });
  };
  const another = () => {
    setSent(null);
    setWork(null);
    drop();
  };
  const result = work?.result?.kind === "summary" ? work.result : null;
  return (
    <div className="page ask">
      {head}
      {!sent && (
        <>
          <div className="summary-head">
            <h2>Which folder should I summarise?</h2>
            <p className="muted">You get key points with their sources</p>
          </div>
          {folder && (
            <div className="composer summary-box">
              <p className="muted">Summarise the documents in…</p>
              <div className="rule-form">
                <Select
                  label="Folder to summarise"
                  value={String(folder.id)}
                  choices={folders.map(({ id, displayPath }) => [String(id), displayPath])}
                  onChange={setChosen}
                />
                <Button look="main" disabled={busy} onClick={() => summarise(folder)}>
                  Summarise
                </Button>
              </div>
            </div>
          )}
          <p className="muted small">Newest documents come first. A large folder can take a few minutes, and may be covered only in part.</p>
        </>
      )}
      {sent && (
        <section className="ask-result" aria-label="Answer">
          <h2 className="chat-mine">{`Summarise ${folderName(sent.displayPath)}`}</h2>
          <span className="reply-mark" data-busy={busy || undefined}>
            <Mark />
          </span>
          <div aria-live="polite">
            <Working work={work} problem={problem} onStop={drop} />
            {result && <SummaryView summary={result} model={work!.model} />}
          </div>
          {!busy && (
            <>
              {result && <TurnActions of="answer" text={wordsOf(result) ?? ""} onAgain={() => summarise(sent)} />}
              <div>
                <Button onClick={another}>Summarise another folder</Button>
              </div>
            </>
          )}
          {result && (
            <form
              className="composer summary-ask"
              onSubmit={(event) => {
                event.preventDefault();
                if (question.trim()) onAsk(String(sent.id), question);
              }}
            >
              <input aria-label="Ask about this folder" placeholder="Ask about this folder…" value={question} onChange={(event) => setQuestion(event.target.value)} />
              <Button look="main" type="submit">
                Ask
              </Button>
            </form>
          )}
        </section>
      )}
    </div>
  );
}

function folderName(path: string): string {
  return path.split(/[\\/]/).findLast(Boolean) ?? path;
}
