import { ArrowUp, Mic, Square, X } from "lucide-react";
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import { Button } from "../../shared/controls";
import { Typed } from "../../shared/Typed";
import { Written } from "../../shared/Written";
import { useTalk, useTalkKeys } from "./use-talk";
import { Wave } from "./Wave";
import "./voice.css";

type Shared = ReturnType<typeof useTalk> & {
  /** Whether a box to write in shows what is said, so that the bar does not. */
  boxed: boolean;
  onBox(boxed: boolean): void;
};
const Talking = createContext<Shared | null>(null);

/** Lets everything inside it talk: the key, the buttons and the bar share one microphone. */
export function CanTalk({ blocked, children }: { blocked: boolean; children: ReactNode }) {
  const { store } = useApp();
  // Leaving the window's content, as when it locks, closes the microphone.
  useEffect(() => () => void store.core.stopVoice().catch(() => undefined), [store]);
  const [boxed, onBox] = useState(false);
  return <Talking value={{ ...useTalk(blocked), boxed, onBox }}>{children}</Talking>;
}

const isOpen = (talking: Shared) => talking.talk?.step === "opening" || talking.talk?.step === "listening";

/** The button in the status bar. */
export function TalkButton() {
  const talking = useContext(Talking);
  const keys = useTalkKeys();
  if (!talking?.can) return null;
  const open = isOpen(talking);
  return (
    <button
      type="button"
      className="talk-button with-icon"
      aria-pressed={open}
      title={`Hold ${keys} to talk, or press this`}
      onClick={() => void (open ? talking.finish() : talking.start("button"))}
    >
      <Mic className="icon" aria-hidden />
      {open ? "Stop listening" : "Talk"}
    </button>
  );
}

/** The microphone inside a box to write in. Before voice is set up, it leads to where that is done. */
export function TalkIcon() {
  const { openSettings } = useApp();
  const { voice } = useAppState();
  const talking = useContext(Talking);
  const keys = useTalkKeys();
  if (!voice || !talking) return null;
  const open = isOpen(talking);
  const label = !talking.can ? "Set up voice" : open ? "Finish speaking" : "Speak";
  return (
    <button
      type="button"
      className="composer-icon composer-talk"
      aria-label={label}
      aria-pressed={talking.can ? open : undefined}
      title={talking.can && !open ? `Speak (hold ${keys})` : label}
      onClick={() => void (!talking.can ? openSettings("voice") : open ? talking.finish() : talking.start("button"))}
    >
      <Mic className="icon" aria-hidden />
    </button>
  );
}

/** How long it has listened. */
function Clock() {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const began = Date.now();
    const timer = setInterval(() => setSeconds(Math.floor((Date.now() - began) / 1000)), 250);
    return () => clearInterval(timer);
  }, []);
  return (
    <span className="talk-clock" aria-hidden>
      {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
    </span>
  );
}

/** What was heard so far. What may still change is paler. */
function Heard({ talking: { talk, heard } }: { talking: Shared }) {
  if (!heard.text) return <span className="muted">Say what you are looking for</span>;
  return <Typed text={heard.text} sure={talk?.step === "working" ? heard.text.length : heard.sure} live />;
}

/** Whether somebody speaks now. The box that asks shows it in itself, and the bar stays away. */
export function useTalkInBox(): boolean {
  const talking = useContext(Talking);
  const onBox = talking?.onBox;
  useEffect(() => {
    onBox?.(true);
    return () => onBox?.(false);
  }, [onBox]);
  return talking !== null && (isOpen(talking) || talking.talk?.step === "working");
}

/** Takes the place of the writing in a box while somebody speaks: the words, the sound, and the two ways to end it. */
export function TalkInBox() {
  const talking = useContext(Talking);
  if (!talking?.talk) return null;
  const { talk, finish, cancel } = talking;
  const open = isOpen(talking);
  return (
    <section className="talk-box" aria-label="Voice" aria-live="polite">
      <p className="talk-box-words">
        <Heard talking={talking} />
        {open && <span className="talk-caret" aria-hidden />}
      </p>
      <p className="visually-hidden">{talk.step === "opening" ? "Opening the microphone…" : talk.step === "listening" ? "Listening" : "Transcribing…"}</p>
      <div className="composer-bar">
        <button type="button" className="composer-icon" title="Cancel" aria-label="Cancel" onClick={cancel}>
          <X className="icon" aria-hidden />
        </button>
        <div className="talk-box-wave">
          <Wave live={talk.step === "listening"} bars={160} />
        </div>
        {talk.step === "listening" && <Clock />}
        <button type="button" className="composer-send" title="Send" aria-label="Send" disabled={!open} onClick={() => void finish()}>
          {open ? <ArrowUp className="icon" aria-hidden /> : <span className="talk-turning" aria-hidden />}
        </button>
      </div>
    </section>
  );
}

/** The bar along the bottom that says at every moment whether Neofile listens, and what it heard. The page makes room for it. */
export function TalkBar() {
  const talking = useContext(Talking);
  const { value, choices } = useSetting("voice.language");
  if (!talking?.can || !talking.talk) return null;
  const { talk, boxed, finish, cancel } = talking;
  const open = isOpen(talking);
  const during = open || talk.step === "working";
  if (during && boxed) return null;
  return (
    <section className="talk" aria-label="Voice" aria-live="polite">
      <div className="talk-words">
        {during && (
          <>
            <p className="talk-state">
              <span className="talk-dot" data-live={talk.step === "listening" || undefined} aria-hidden />
              <strong>{talk.step === "opening" ? "Opening the microphone…" : talk.step === "listening" ? "Listening" : "Transcribing…"}</strong>
              <span>{choices.find(([language]) => language === value)?.[1]}</span>
              {talk.step === "listening" && <Clock />}
            </p>
            <h2>
              <Heard talking={talking} />
            </h2>
            {open && "by" in talk && (
              <p className="visually-hidden">{talk.by === "key" ? "Release the key to stop." : "Press Done when you have finished."}</p>
            )}
          </>
        )}
        {talk.step === "found" && (
          <>
            <p className="talk-state">You said: “{talk.said.text}”</p>
            <h2>{talk.text}</h2>
          </>
        )}
        {talk.step === "about" && (
          <>
            <h2>{talk.said.text}</h2>
            <Written text={talk.text} />
          </>
        )}
        {talk.step === "problem" && (
          <>
            <h2>That did not work</h2>
            <p>{talk.text}</p>
          </>
        )}
      </div>
      {during && (talk.step === "working" ? <span className="talk-turning" aria-hidden /> : <Wave live={talk.step === "listening"} />)}
      <div className="talk-buttons">
        {during ? (
          <>
            <Button onClick={cancel}>Cancel</Button>
            {open && (
              <Button look="main" icon={Square} onClick={() => void finish()}>
                Done
              </Button>
            )}
          </>
        ) : (
          <Button look="icon" icon={X} aria-label="Close" onClick={cancel} />
        )}
      </div>
    </section>
  );
}
