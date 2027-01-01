import { FolderOpen, MessageCircleQuestionMark, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { FileRow, Question } from "../../bridge/types";
import { Button, Message, Panel, Progress, Segments, Select } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { placeName } from "../files/places";
import { useFileActions } from "../files/use-file-actions";
import { FolderSummary, Requests } from "./Requests";

const POLL_MS = 400;
const MOST_LETTERS = 1000;

const WORKING: Partial<Record<Question["state"], string>> = {
  searching: "Looking for passages in your documents…",
  starting: "Opening the model. This takes a while the first time…",
  answering: "Writing an answer…",
};

/** Why there is no answer, in words. Every other reason means that the check held the answer back. */
const REASONS: Record<string, string> = {
  nothing_found: "No document that was read has words or a meaning close to your question.",
  not_in_passages: "The closest passages do not say it.",
  cut_off: "The answer became too long. Ask about one thing at a time.",
  needs_current: "News, weather, prices, dates and other things that change need the internet, and Nearfold does not use it for questions.",
  unknown: "The model on this PC is not sure, so it does not guess. Try other words, or ask about something in your files.",
};
const HELD_BACK = "The model wrote something that these documents do not clearly support, so it is not shown.";

/** Questions about the person's documents. An answer is only ever shown together with its sources. */
/** Something said aloud, or written on the Overview. The number tells two of the same words apart. */
export type Spoken = { request: string; aloud: boolean; number: number };

export function Ask({ spoken }: { spoken: Spoken | null }) {
  const { openSettings } = useApp();
  const { ai, roots } = useAppState();
  const asking = useSetting("assistant.on");
  const ready = ai?.models.some((model) => model.purpose === "answers" && model.here);
  if (asking.value !== "on") {
    return (
      <Message
        alone
        icon={MessageCircleQuestionMark}
        title="Ask about your files"
        text="An AI model on this PC can answer questions from your documents and show where each answer comes from. It needs a model file of 2.6 GB or more and about 4 GB of free memory. It is off until you switch it on."
      >
        <Button look="main" onClick={() => asking.set("on")}>
          Switch on
        </Button>
      </Message>
    );
  }
  if (!ready) {
    return (
      <Message
        alone
        icon={MessageCircleQuestionMark}
        title="Add a model for answers"
        text="Nearfold does not download one by itself. Settings lists the models that you can download."
      >
        <Button look="main" onClick={() => openSettings("ai")}>
          Open AI settings
        </Button>
      </Message>
    );
  }
  if (roots.length === 0) {
    return <Message alone icon={FolderOpen} title="No folders added" text="Answers come from the documents in your folders. Add a folder in Files first." />;
  }
  return <Modes key={spoken?.number ?? 0} request={spoken?.request ?? null} aloud={spoken?.aloud ?? false} />;
}

const MODES = [
  ["ask", "Answer a question"],
  ["request", "Do something"],
  ["summary", "Summarise a folder"],
] as const;

function Modes({ request, aloud }: { request: string | null; aloud: boolean }) {
  const [mode, setMode] = useState(request === null ? "ask" : "request");
  const [first, setFirst] = useState("");
  const head = (
    <div className="spread storage-head">
      <h1>Ask</h1>
      <Segments label="What to do" value={mode} choices={MODES} onChange={setMode} />
    </div>
  );
  if (mode === "summary") return <FolderSummary head={head} />;
  if (mode === "ask") return <Questions head={head} first={first} spoken={request !== null && first !== ""} aloud={aloud} />;
  return (
    <Requests
      head={head}
      spoken={request}
      onAsk={(question) => {
        setFirst(question);
        setMode("ask");
      }}
    />
  );
}

/** `first` is what the person wrote elsewhere on this screen. They still press the button, unless they said it. */
function Questions({ head, first, spoken, aloud: said }: { head: ReactNode; first: string; spoken: boolean; aloud: boolean }) {
  const reads = useSetting("voice.read").value === "on" && spoken && said;
  const { store } = useApp();
  const { roots } = useAppState();
  const [root, setRoot] = useState("all");
  const [text, setText] = useState(first);
  const [asked, setAsked] = useState<Question | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const working = asked !== null && asked.state in WORKING;

  useEffect(() => {
    let current = true;
    // The question goes on while another screen is open.
    store.core.getQuestion().then(
      (question) => current && setAsked((now) => now ?? question),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [store]);

  useEffect(() => {
    if (!working) return;
    let current = true;
    const timer = setInterval(() => {
      store.core.getQuestion().then(
        (question) => current && setAsked(question),
        (error: unknown) => current && setProblem(store.explain(error).message),
      );
    }, POLL_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [store, working]);

  const ask = async () => {
    if (!text.trim() || working) return;
    setProblem(null);
    try {
      setAsked(await store.core.askQuestion(text, roots.some(({ id }) => String(id) === root) ? Number(root) : null));
    } catch (error) {
      setProblem(store.explain(error).message);
    }
  };
  const latest = useRef(ask);
  useEffect(() => {
    latest.current = ask;
  });
  useEffect(() => {
    if (spoken) void latest.current();
  }, [spoken]);
  const aloud = reads && asked && asked.question === first && !working ? spokenAnswer(asked) : null;
  useEffect(() => {
    if (aloud) void store.core.readAloud(aloud).catch(() => undefined);
  }, [store, aloud]);
  const drop = () => {
    setAsked(null);
    void store.attempt(() => store.core.dropQuestion());
  };

  return (
    <div className="page ask">
      {head}
      <form
        className="ask-form"
        onSubmit={(event: FormEvent) => {
          event.preventDefault();
          void ask();
        }}
      >
        <textarea
          aria-label="Your question"
          placeholder="Ask one thing: about your documents, or a general question"
          rows={2}
          maxLength={MOST_LETTERS}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event: KeyboardEvent) => {
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            event.preventDefault();
            void ask();
          }}
        />
        {working ? (
          <Button onClick={drop}>Stop</Button>
        ) : (
          <Button look="main" type="submit" disabled={!text.trim()}>
            Get answer
          </Button>
        )}
      </form>
      {roots.length > 1 && (
        <Select
          label="Folder to look in"
          value={root}
          choices={[["all", "In all folders"], ...roots.map(({ id, displayPath }) => [String(id), displayPath] as const)]}
          onChange={setRoot}
        />
      )}
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      {asked && <Result asked={asked} onDrop={drop} />}
      {!asked && !problem && (
        <p className="muted">
          For example “How much notice do I have to give for the flat?” or “What can you do?” Answers can be wrong, so each
          one from your documents comes with the sentences it is based on, and a general one says that it is not from your files. Questions and answers are forgotten when Nearfold closes.
        </p>
      )}
    </div>
  );
}

/** What is said when there is no answer. */
function noAnswer({ why }: Question): string {
  if (why === "needs_current") return "I work offline, so I can’t check that.";
  if (why === "unknown") return "I couldn’t find this in your documents, and I don’t know it well enough to say.";
  return "Your documents do not hold enough to answer this.";
}

/** What is read aloud. The sources stay on the screen. */
function spokenAnswer(asked: Question): string {
  if (asked.state === "failed") return asked.problem ?? "";
  if (asked.state !== "answered") return noAnswer(asked);
  const said = asked.statements.map(({ text }) => text).join(" ");
  return asked.general ? `Not from your files, and it may be wrong. ${said}` : said;
}

function Result({ asked, onDrop }: { asked: Question; onDrop(): void }) {
  const doing = WORKING[asked.state];
  return (
    <section className="ask-result" aria-label="Answer">
      <div className="spread">
        <h2>{asked.question}</h2>
        {!doing && (
          <Button small onClick={onDrop}>
            Clear
          </Button>
        )}
      </div>
      <div aria-live="polite">
        {doing && (
          <>
            <p className="muted">{doing}</p>
            <Progress label="Working on the answer" paused={false} />
          </>
        )}
        {asked.state === "answered" && asked.about && <p className="answer">{asked.statements.map(({ text }) => text).join("\n\n")}</p>}
        {asked.state === "answered" && asked.general && <General asked={asked} />}
        {asked.state === "answered" && !asked.about && !asked.general && <Answered asked={asked} />}
        {asked.state === "notEnough" && <NotEnough asked={asked} />}
        {asked.state === "failed" && (
          <Message icon={TriangleAlert} tone="warning" title="There is no answer" text={asked.problem ?? ""} />
        )}
      </div>
    </section>
  );
}

function Answered({ asked }: { asked: Question }) {
  return (
    <>
      <p className="answer">
        {asked.statements.map(({ text, sources }) => (
          <span key={text}>
            {text} <span className="small muted">{sources.map((number) => `[${number}]`).join(" ")}</span>{" "}
          </span>
        ))}
      </p>
      <h3>From your documents</h3>
      <Panel>
        {asked.sources.map((source) => (
          <Place key={source.number} number={source.number} file={source.file} place={placeName(source.place)}>
            <blockquote>{source.quote}</blockquote>
          </Place>
        ))}
      </Panel>
      <p className="small muted">
        {`Written by ${asked.model ?? "a model"} on this PC. It can be wrong, so compare it with these sentences.`}
      </p>
    </>
  );
}

/** What the model knows by itself. It must never look like an answer from the files. */
function General({ asked }: { asked: Question }) {
  return (
    <>
      <p className="small">
        <strong>Not from your files.</strong>
        {` General knowledge of ${asked.model ?? "the model"} on this PC. Nothing has checked it, and it can be wrong.`}
      </p>
      <p className="answer">{asked.statements.map(({ text }) => text).join(" ")}</p>
    </>
  );
}

function NotEnough({ asked }: { asked: Question }) {
  return (
    <>
      <p className="answer">{noAnswer(asked)}</p>
      <p className="muted">{REASONS[asked.why ?? ""] ?? HELD_BACK}</p>
      {asked.closest.length > 0 && (
        <>
          <h3>The closest lines in your documents</h3>
          <Panel>
            {asked.closest.map(({ file, place, quote }) => (
              <Place key={file.id} file={file} place={placeName(place)}>
                {quote && <blockquote>{quote}</blockquote>}
              </Place>
            ))}
          </Panel>
        </>
      )}
    </>
  );
}

type PlaceProps = { number?: number; file: FileRow; place: string; children?: React.ReactNode };

export function Place({ number, file, place, children }: PlaceProps) {
  const actions = useFileActions();
  return (
    <div className="line ask-place">
      {number !== undefined && <span className="small muted">{`[${number}]`}</span>}
      <FileIcon extension={file.extension} />
      <div className="line-text">
        <div>
          <span title={file.displayFolder}>{file.name}</span> <span className="small muted">{place}</span>
        </div>
        {children}
      </div>
      <Button small aria-label={`Open ${file.name}`} onClick={() => void actions.open(file)}>
        Open
      </Button>
      <Button small aria-label={`Show ${file.name} in its folder`} onClick={() => void actions.reveal(file)}>
        Show in folder
      </Button>
    </div>
  );
}
