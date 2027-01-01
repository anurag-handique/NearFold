import { Mic, X } from "lucide-react";
import { useEffect } from "react";
import { useApp } from "../../app/context";
import { Button } from "../../shared/controls";
import { useTalk } from "./use-talk";
import "./voice.css";

/** The button in the status bar, and the panel that says at every moment whether Nearfold listens. */
export function Talk({ blocked }: { blocked: boolean }) {
  const { store } = useApp();
  const { can, talk, start, finish, cancel } = useTalk(blocked);
  // Leaving the window's content, as when it locks, closes the microphone.
  useEffect(() => () => void store.core.stopVoice().catch(() => undefined), [store]);
  if (!can) return null;
  const open = talk?.step === "opening" || talk?.step === "listening";
  return (
    <>
      <button
        type="button"
        className="talk-button with-icon"
        aria-pressed={open}
        title="Hold Ctrl+Space to talk, or press this"
        onClick={() => void (open ? finish() : start("button"))}
      >
        <Mic className="icon" aria-hidden />
        {open ? "Stop listening" : "Talk"}
      </button>
      {talk && (
        <section className="talk" aria-label="Voice" aria-live="polite" data-open={open}>
          <Mic className="icon" aria-hidden />
          {(talk.step === "opening" || talk.step === "listening") && (
            <>
              <h2>{talk.step === "opening" ? "Opening the microphone…" : "Listening"}</h2>
              <p>{talk.by === "key" ? "Release the key to stop." : "Press Stop when you are done."}</p>
              <p className="small muted">The sound stays on this PC and is not kept.</p>
            </>
          )}
          {talk.step === "working" && (
            <>
              <h2>Writing down what you said…</h2>
              <p className="small muted">The first time takes a few seconds longer.</p>
            </>
          )}
          {talk.step === "found" && (
            <>
              <h2>{talk.text}</h2>
              <p className="small muted">You said: “{talk.said.text}”</p>
            </>
          )}
          {talk.step === "about" && (
            <>
              <h2>{talk.said.text}</h2>
              <p className="answer">{talk.text}</p>
            </>
          )}
          {talk.step === "problem" && (
            <>
              <h2>That did not work</h2>
              <p>{talk.text}</p>
            </>
          )}
          <div className="talk-buttons">
            {open || talk.step === "working" ? (
              <>
                <Button small onClick={cancel}>
                  Cancel
                </Button>
                {open && talk.by === "button" && (
                  <Button small look="main" onClick={() => void finish()}>
                    Stop
                  </Button>
                )}
              </>
            ) : (
              <Button look="icon" icon={X} aria-label="Close" onClick={cancel} />
            )}
          </div>
        </section>
      )}
    </>
  );
}
