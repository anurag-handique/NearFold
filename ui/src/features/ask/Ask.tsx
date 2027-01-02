import { FileText, FolderOpen, RotateCcw, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { FileRow, Question } from "../../bridge/types";
import { Button, Message, Panel } from "../../shared/controls";
import { formatDate, formatSize } from "../../shared/format";
import { useFormats } from "../../app/context";
import { FileIcon } from "../../shared/file-types";
import { dayText } from "../knowledge/shared";
import { MEANINGS } from "../overview/ComingUp";
import { placeName } from "../files/places";
import { useFileActions } from "../files/use-file-actions";
import { CAUTION, Composer, FolderMenu, ModelMenu, ModeMenu, type Mode } from "./Composer";
import { forget, historyOf, keep, keepPage, pageOf, withTalk, type Turn } from "./history";
import { READY } from "./ready";
import { FolderSummary, Requests } from "./Requests";
import { Thinking } from "./Thinking";
import { Greeting } from "./Greeting";
import { SavedQuestions } from "./SavedQuestions";
import { Recents } from "./Recents";
import { useAssistant } from "./use-work";
import { Mark } from "../../shared/Mark";
import { stillness } from "../../shared/stillness";
import { Typed } from "../../shared/Typed";
import { spokenText } from "../../shared/lists";
import { Written } from "../../shared/Written";
import { TurnActions } from "./TurnActions";
import { useFollow } from "./use-follow";
import { AskIcon } from "../../shared/ask-icon";

const POLL_MS = 200;
/** An answer that is there at once still follows a short moment of thought. */
const THINKING_MS = 600;

/** What is said while the model works, for each thing it does. */
const WORKING: Partial<Record<Question["state"], readonly string[]>> = {
  searching: ["Searching your files"],
  starting: ["Warming up"],
  answering: ["Reading", "Thinking", "Writing"],
};

/** Why there is no answer, in words. Every other reason means that the check held the answer back. */
const REASONS: Record<string, string> = {
  nothing_found: "Nothing in them matches your question.",
  not_in_passages: "The closest passages do not say it.",
  cut_off: "The answer became too long. Ask about one thing at a time.",
};
const HELD_BACK = "The model wrote something that these documents do not clearly support, so it is not shown.";

/** Questions about the person's documents. An answer is only ever shown together with its sources. */
/** Something said aloud, or written on the Overview, or null to summarise a folder. The number tells two of the same apart. */
export type Spoken = { request: string | null; aloud: boolean; number: number };

export function Ask({ spoken }: { spoken: Spoken | null }) {
  const { openSettings } = useApp();
  const { ai, roots } = useAppState();
  const asking = useSetting("assistant.on");
  const ready = ai?.models.some((model) => model.purpose === "answers" && model.here);
  if (asking.value !== "on") {
    return (
      <Message
        alone
        icon={AskIcon}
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
        icon={AskIcon}
        title="Add a model for answers"
        text="Neofile does not download one by itself. Settings lists the models that you can download."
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
  return (
    <Modes
      key={spoken?.number ?? 0}
      start={!spoken ? "ask" : spoken.request === null ? "summary" : "request"}
      request={spoken?.request ?? null}
      aloud={spoken?.aloud ?? false}
    />
  );
}

function Modes({ start, request, aloud }: { start: Mode; request: string | null; aloud: boolean }) {
  const { store } = useApp();
  // The way of asking is the one used last, unless something was brought here.
  const [mode, setMode] = useState<Mode>(() => {
    if (start === "ask" && request === null) return pageOf(store).mode;
    // Said about the chosen file, so it goes on in the same conversation.
    return start === "request" && pageOf(store).file ? "ask" : start;
  });
  /** What is asked as soon as the chat is there. `plain`: it was read as a request before, and is a question after all. */
  const [first, setFirst] = useState(() => ({ text: mode === "ask" ? (request ?? "") : "", plain: false }));
  /** What was asked as a question and is a request. */
  const [moved, setMoved] = useState<{ text: string; summarise: boolean; number: number } | null>(null);
  useEffect(() => keepPage(store, { mode }), [store, mode]);
  /** Drawn again when a conversation is deleted from beside a request. */
  const [, setRemoved] = useState(0);
  /** The folder that a question from the summary is about. */
  const [askedIn, setAskedIn] = useState<string>();
  const change = (next: Mode) => {
    setAskedIn(undefined);
    setFirst({ text: "", plain: false });
    setMoved(null);
    setMode(next);
  };
  const modes = <ModeMenu mode={mode} onMode={change} />;
  const askNow = (question: string) => {
    setFirst({ text: question, plain: true });
    setMode("ask");
  };
  const toRequest = (text: string, summarise: boolean) => {
    setMoved((before) => ({ text, summarise, number: (before?.number ?? 0) + 1 }));
    setMode("request");
  };
  /** The file that was chosen in the chat. It stays chosen until the person takes it out or begins anew. */
  const [file, setFile] = useState<FileRow | null>(() => pageOf(store).file);
  useEffect(() => keepPage(store, { file }), [store, file]);
  const toChat = () => change("ask");
  // Every way of asking shows in the same chat, with the same column beside it.
  const beside = () => {
    const { talks, open } = historyOf(store);
    return (
      <Recents
        talks={talks}
        open={null}
        onShow={({ id, turns }) => {
          keep(store, id, turns);
          toChat();
        }}
        onRemove={(id) => {
          forget(store, id);
          setRemoved((count) => count + 1);
        }}
        onNew={() => {
          setFile(null);
          keep(store, Math.max(open, ...talks.map(({ id }) => id)) + 1, []);
          toChat();
        }}
      />
    );
  };
  if (mode === "summary") {
    return (
      <div className="ask-layout">
        <div className="chat chat-start">
        <FolderSummary
        onAsk={(folder, question) => {
          setAskedIn(folder);
          askNow(question);
        }}
        head={
          <div className="spread">
            <h1 className="visually-hidden">Ask</h1>
            {modes}
          </div>
        }
        />
        </div>
        {beside()}
      </div>
    );
  }
  // What was written elsewhere, or chosen with one click, is asked at once.
  const chosen = { file, onFile: setFile };
  if (mode === "ask") return <Questions modes={modes} folder={askedIn} first={first.text} plain={first.plain} aloud={aloud} onSummary={() => change("summary")} onChange={toRequest} {...chosen} />;
  return <Requests key={moved?.number ?? 0} modes={modes} spoken={moved?.text ?? request} summarise={moved?.summarise ?? false} onAsk={askNow} onChat={toChat} side={beside()} {...chosen} />;
}

type QuestionsProps = {
  modes: ReactNode;
  /** Chosen before the chat was opened. */
  folder?: string | undefined;
  /** What the person wrote or said elsewhere. It is asked at once. */
  first: string;
  /** It was read as a request before, and is a question after all. */
  plain: boolean;
  aloud: boolean;
  onSummary(): void;
  onChange(request: string, summarise: boolean): void;
  file: FileRow | null;
  onFile(file: FileRow | null): void;
};

/** A question and its answer, with those asked before it above, for as long as this screen is open. */
function Questions({ modes, folder, first, plain, aloud: said, onSummary, onChange, file, onFile }: QuestionsProps) {
  const reads = useSetting("voice.read").value === "on" && first !== "" && said;
  const { store } = useApp();
  const actions = useFileActions();
  const { roots } = useAppState();
  const { ai, profile } = useAppState();
  // The same choice as in Settings. With one model here, that one answers whatever the choice says.
  const choice = useSetting("assistant.model");
  const here = ai?.models.filter((each) => each.purpose === "answers" && each.here) ?? [];
  const model = choice.value === "careful" ? here.at(-1) : here[0];
  const switches = here.length > 1
    ? [
        { label: `${here[0]!.name} (faster)`, checked: choice.value !== "careful", onSelect: () => choice.set("fast") },
        { label: `${here.at(-1)!.name} (more careful)`, checked: choice.value === "careful", onSelect: () => choice.set("careful") },
      ]
    : [{ label: here[0]?.name ?? "", checked: true }];
  const [root, setRoot] = useState(folder ?? "all");
  const [text, setText] = useState(first);
  // What was asked before is shown again, unless something new was brought here.
  const [opened] = useState(() => {
    const { talks, open } = historyOf(store);
    const turns = talks.find(({ id }) => id === open)?.turns ?? [];
    return (first && !file) || turns.length === 0 ? { talks, open: talks.length ? Math.max(...talks.map(({ id }) => id)) + 1 : 1, turns: [] } : { talks, open, turns };
  });
  const [talk, setTalk] = useState(opened.open);
  const [talks, setTalks] = useState(opened.talks);
  const [asked, setAsked] = useState<Turn | null>(opened.turns.at(-1) ?? null);
  const [past, setPast] = useState<readonly Turn[]>(opened.turns.slice(0, -1));
  const [problem, setProblem] = useState<string | null>(null);
  const askedAt = useRef(0);
  /** The question now shown was asked here, so its answer is waited for and types itself. */
  const [fresh, setFresh] = useState(false);
  const working = asked !== null && !asked.stopped && asked.state in WORKING;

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

  /** The chosen file was chosen just now, and the person has not said what to do with it. */
  const [offers, setOffers] = useState(false);
  const [focus, setFocus] = useState(0);
  const choose = (next: FileRow) => {
    onFile(next);
    setOffers(true);
    setFocus((count) => count + 1);
  };
  /** Begins a sentence that the person ends. */
  const begin = (words: string) => {
    setText(words);
    setFocus((count) => count + 1);
  };
  const ask = async (question = text, asIs = false) => {
    if (!question.trim() || working) return;
    setProblem(null);
    try {
      const next = await store.core.askQuestion(question, roots.some(({ id }) => String(id) === root) ? Number(root) : null, file?.id ?? null, asIs);
      setOffers(false);
      if (next.act === "open" || next.act === "show") {
        void store.core.dropQuestion().catch(() => undefined);
        setText("");
        if (file) void (next.act === "open" ? actions.open(file) : actions.reveal(file));
        return;
      }
      if (next.act) {
        void store.core.dropQuestion().catch(() => undefined);
        onChange(next.question, next.act === "summarise");
        return;
      }
      if (asked && !working) setPast((before) => [...before, asked]);
      askedAt.current = Date.now();
      setAsked(next);
      setFresh(true);
      setText("");
    } catch (error) {
      setProblem(store.explain(error).message);
    }
  };
  const latest = useRef(ask);
  useEffect(() => {
    latest.current = ask;
  });
  useEffect(() => {
    if (first) void latest.current(first, plain);
  }, [first, plain]);
  const aloud = reads && asked && asked.question === first && !working ? spokenAnswer(asked) : null;
  // It is said as it appears, not before.
  useEffect(() => {
    if (!aloud) return undefined;
    const timer = setTimeout(() => void store.core.readAloud(aloud).catch(() => undefined), stillness() ? 0 : Math.max(0, askedAt.current + THINKING_MS - Date.now()));
    return () => clearTimeout(timer);
  }, [store, aloud]);
  useEffect(() => {
    keep(store, talk, asked ? [...past, asked] : past);
  }, [store, talk, past, asked]);
  const listed = withTalk(talks, talk, asked ? [...past, asked] : past);
  // Leaving a conversation ends what the model is doing for it.
  const show = (id: number, turns: readonly Turn[]) => {
    if (working) keep(store, talk, [...past, { ...asked, stopped: true }]);
    setTalks(historyOf(store).talks);
    setProblem(null);
    setFresh(false);
    setOffers(false);
    onFile(null);
    setTalk(id);
    setPast(turns.slice(0, -1));
    setAsked(turns.at(-1) ?? null);
    void store.attempt(() => store.core.dropQuestion());
  };
  const startNew = () => show(Math.max(talk, ...listed.map(({ id }) => id)) + 1, []);
  const remove = (id: number) => {
    forget(store, id);
    setTalks(historyOf(store).talks);
    if (id !== talk) return;
    // The open one goes from the screen too, and what the model does for it ends.
    setProblem(null);
    setFresh(false);
    setTalk(Math.max(talk, ...listed.map((each) => each.id)) + 1);
    setPast([]);
    setAsked(null);
    void store.attempt(() => store.core.dropQuestion());
  };
  // The model is told at once. What was asked stays, with a note of what happened.
  const stop = () => {
    setAsked((now) => now && { ...now, stopped: true });
    void store.attempt(() => store.core.dropQuestion());
  };
  const empty = !asked && past.length === 0;
  const follow = useFollow(`${talk} ${past.length} ${offers && !working ? file?.id : ""}`);

  const box = (
    <Composer
      label="Your question"
      placeholder={file ? `Ask about ${file.name}, or say what to do with it` : empty ? "Ask about your files" : "Ask another question"}
      file={file}
      onLeaveFile={() => {
        onFile(null);
        setOffers(false);
      }}
      focus={focus}
      text={text}
      onText={setText}
      onSend={() => void ask()}
      send="Get answer"
      onStop={working ? stop : undefined}
    >
      {roots.length > 1 && <FolderMenu folders={roots.map(({ id, displayPath }) => [String(id), displayPath] as const)} value={root} onChange={setRoot} />}
      {modes}
      {model && <ModelMenu name={model.name} groups={[switches]} />}
    </Composer>
  );
  const alert = problem && (
    <p className="problem" role="alert">
      {problem}
    </p>
  );

  const side = <Recents talks={listed} open={talk} onShow={({ id, turns }) => show(id, turns)} onRemove={remove} onNew={startNew} />;

  if (empty) {
    return (
      <div className="ask-layout">
        <div className="chat chat-start">
        <h1 className="visually-hidden">Ask</h1>
        <Greeting line={greeting(profile?.name ?? "")} />
        {box}
        {alert}
        <div className="chat-ideas">
          {READY.map(([Icon, label, question]) => (
            <button key={question} type="button" className="ask-idea" title={question} onClick={() => void ask(question)}>
              <Icon className="icon" aria-hidden />
              <span>{label}</span>
            </button>
          ))}
          <button type="button" className="ask-idea" onClick={onSummary}>
            <FileText className="icon" aria-hidden />
            <span>Summarise a folder</span>
          </button>
        </div>
        <SavedQuestions onAsk={(question) => void ask(question)} />
        <p className="chat-caution">{CAUTION}</p>
        </div>
        {side}
      </div>
    );
  }
  return (
    <div className="ask-layout">
      <div className="chat">
      <h1 className="visually-hidden">Ask</h1>
      <div ref={follow} className="chat-talk">
        {past.map((each, at) => (
          // oxlint-disable-next-line react/no-array-index-key -- questions are only ever added at the end
          <Result key={at} asked={each} onAgain={() => void ask(each.question)} onEdit={() => begin(each.question)} onChoose={choose} />
        ))}
        {asked && <Result key={`${talk}-${past.length}`} asked={asked} live={fresh} onAgain={() => void ask(asked.question)} onEdit={() => begin(asked.question)} onChoose={choose} />}
        {offers && file && !working && (
          <Offers key={file.id} file={file} onBegin={begin} onSummarise={() => onChange(`Summarise ${file.name}`, true)} />
        )}
      </div>
      <div className="chat-foot">
        {alert}
        {box}
        <p className="chat-caution">{CAUTION}</p>
      </div>
      </div>
      {side}
    </div>
  );
}

/** The time of day, and the first name from the profile if there is one. */
function greeting(name: string): string {
  const hour = new Date().getHours();
  const time = hour >= 5 && hour < 12 ? "Good morning" : hour >= 12 && hour < 17 ? "Good afternoon" : "Good evening";
  const [first] = name.trim().split(/\s+/);
  return first ? `${time}, ${first}` : time;
}

/** What is said when there is no answer. */
function noAnswer({ why }: Question): string {
  if (why === "nothing_found") return "I can help with your files only.";
  return "Your documents do not hold enough to answer this.";
}

/** What is read aloud. The sources stay on the screen. */
function spokenAnswer(asked: Question): string {
  if (asked.state === "failed") return asked.problem ?? "";
  if (asked.state !== "answered") return noAnswer(asked);
  return spokenText(asked.statements.map(({ text }) => text).join(" "));
}

function named(title: string, lines: string[]): string {
  return lines.length > 0 ? `\n\n${title}${lines.join("\n")}` : "";
}

/** An answer as plain text, to copy or share. Folders stay out of it, because they can name the person. */
function answerText(asked: Question): string {
  if (asked.state === "failed") return asked.problem ?? "";
  if (asked.state !== "answered") return noAnswer(asked) + named("The closest lines:\n", asked.closest.map(({ file, place, quote }) => `- ${file.name}, ${placeName(place)}${quote ? `: ${quote}` : ""}`));
  if (asked.about) return asked.statements.map(({ text }) => text).join("\n\n");
  const words = asked.statements.map(({ text, sources }) => [text, ...sources.map((number) => `[${number}]`)].join(" ")).join(" ");
  if (asked.files.length > 0) return words + named("", asked.files.map(({ file, day, line }, at) => `${at + 1}. ${file.name}${day ? `, ${dayText(day)}` : ""}${line ? `: ${line}` : ""}`));
  return words + named("Sources:\n", asked.sources.map(({ number, file, place }) => `[${number}] ${file.name}, ${placeName(place)}`));
}

/** A file was chosen, so Neofile asks what to do with it. */
function Offers({ file, onBegin, onSummarise }: { file: FileRow; onBegin(words: string): void; onSummarise(): void }) {
  const actions = useFileActions();
  const { suggests } = useAssistant();
  const place = useRef<HTMLElement>(null);
  useEffect(() => {
    // No value is given back: newer browsers return a promise here, and React would call it.
    void place.current?.scrollIntoView?.({ block: "nearest" });
  }, []);
  return (
    <section ref={place} className="ask-result" aria-label="The chosen file">
      <h2 className="chat-mine">{file.name}</h2>
      <span className="reply-mark">
        <Mark />
      </span>
      <div aria-live="polite">
        <p className="answer">{`What do you want to do with ${file.name}?`}</p>
        <p className="small muted">{file.displayFolder}</p>
        <div className="ask-offers">
          <Button onClick={() => void actions.open(file)}>Open</Button>
          <Button onClick={() => void actions.reveal(file)}>Show in folder</Button>
          <Button onClick={onSummarise}>Summarise</Button>
          <Button onClick={() => onBegin("")}>Ask about it</Button>
          {suggests && <Button onClick={() => onBegin("Move it to ")}>Move</Button>}
          {suggests && <Button onClick={() => onBegin("Rename it to ")}>Rename</Button>}
        </div>
      </div>
    </section>
  );
}

function Result({ asked, live = false, onAgain, onEdit, onChoose }: { asked: Turn; live?: boolean; onAgain(): void; onEdit(): void; onChoose(file: FileRow): void }) {
  // Even an answer that is ready at once is shown after a short moment of thought.
  const [held, setHeld] = useState(() => live && !stillness());
  useEffect(() => {
    if (!held) return undefined;
    const timer = setTimeout(() => setHeld(false), THINKING_MS);
    return () => clearTimeout(timer);
  }, [held]);
  const doing = asked.stopped ? undefined : (WORKING[asked.state] ?? (held ? ["Thinking"] : undefined));
  const state = held || asked.stopped ? undefined : asked.state;
  return (
    <section className="ask-result" aria-label="Answer">
      <h2 className="chat-mine">{asked.question}</h2>
      <TurnActions of="request" text={asked.question} onEdit={onEdit} />
      {/* Who answers, by the mark of the app. */}
      <span className="reply-mark" data-busy={doing ? true : undefined}>
        <Mark />
      </span>
      <div aria-live="polite">
        {asked.stopped && (
          <p className="stopped muted">
            <span>Response stopped</span>
            <button type="button" className="composer-icon" title="Ask again" aria-label="Ask again" onClick={onAgain}>
              <RotateCcw className="icon" aria-hidden />
            </button>
          </p>
        )}
        {doing && <Thinking key={asked.state} words={doing} />}
        {state === "answered" && asked.about && <Written text={asked.statements.map(({ text }) => text).join("\n\n")} live={live} />}
        {doing && !asked.stopped && asked.closest.length > 0 && <Closest asked={asked} title="Possibly related" />}
        {state === "answered" && asked.files.length > 0 && <Found asked={asked} live={live} onChoose={onChoose} />}
        {state === "answered" && !asked.about && asked.files.length === 0 && <Answered asked={asked} live={live} />}
        {state === "notEnough" && <NotEnough asked={asked} />}
        {state === "failed" && (
          <Message icon={TriangleAlert} tone="warning" title="There is no answer" text={asked.problem ?? ""} />
        )}
      </div>
      {state && !doing && <TurnActions of="answer" text={answerText(asked)} spoken={spokenAnswer(asked)} onAgain={onAgain} />}
    </section>
  );
}

function Answered({ asked, live }: { asked: Question; live: boolean }) {
  return (
    <>
      <p className="answer">
        {asked.statements.map(({ text, sources }) => (
          <span key={text}>
            <Typed text={text} live={live} /> <span className="small muted">{sources.map((number) => `[${number}]`).join(" ")}</span>{" "}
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
      <p className="small muted">{`Written by ${asked.model ?? "a model"} on this PC.`}</p>
    </>
  );
}

/** What the index answers by itself: files, or dates in them. */
function Found({ asked, live, onChoose }: { asked: Question; live: boolean; onChoose(file: FileRow): void }) {
  const formats = useFormats();
  return (
    <>
      <p className="answer">
        <Typed text={asked.statements.map(({ text }) => text).join(" ")} live={live} />
      </p>
      <Panel>
        {asked.files.map(({ file, day, meaning, line }) => (
          <Place key={`${file.id} ${day}`} file={file} onChoose={() => onChoose(file)} place={day ? `${MEANINGS[meaning ?? ""] ?? "Date"} ${dayText(day)}` : `${file.displayFolder} · ${formatSize(file.size)} · changed ${formatDate(file.modifiedMs, formats)}`}>
            {line && <blockquote>{line}</blockquote>}
          </Place>
        ))}
      </Panel>
    </>
  );
}

function Closest({ asked, title }: { asked: Question; title: string }) {
  return (
    <>
      <h3>{title}</h3>
      <Panel>
        {asked.closest.map(({ file, place, quote }) => (
          <Place key={file.id} file={file} place={placeName(place)}>
            {quote && <blockquote>{quote}</blockquote>}
          </Place>
        ))}
      </Panel>
    </>
  );
}

function NotEnough({ asked }: { asked: Question }) {
  return (
    <>
      <p className="answer">{noAnswer(asked)}</p>
      <p className="muted">{REASONS[asked.why ?? ""] ?? HELD_BACK}</p>
      {asked.closest.length > 0 && <Closest asked={asked} title="The closest lines in your documents" />}
    </>
  );
}

type PlaceProps = { number?: number; file: FileRow; place: string; /** The file can be chosen to go on with. */ onChoose?: () => void; children?: React.ReactNode };

export function Place({ number, file, place, onChoose, children }: PlaceProps) {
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
      {onChoose && (
        <Button small look="main" aria-label={`Choose ${file.name}`} onClick={onChoose}>
          Choose
        </Button>
      )}
      <Button small aria-label={`Open ${file.name}`} onClick={() => void actions.open(file)}>
        Open
      </Button>
      <Button small aria-label={`Show ${file.name} in its folder`} onClick={() => void actions.reveal(file)}>
        Show in folder
      </Button>
    </div>
  );
}
