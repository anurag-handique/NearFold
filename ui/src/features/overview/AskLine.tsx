import { Copy, FileText, FolderTree } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import { hasTitleBar } from "../../app/TitleBar";
import { Button } from "../../shared/controls";
import { READY } from "../ask/ready";
import { useCanTalk, useTalkKeys } from "../voice/use-talk";
import { AskIcon } from "../../shared/ask-icon";

const MOST_LETTERS = 1000;

/** The way to the assistant: a place to ask, or what it can do while it is not set up. Nothing in a version without AI. */
export function AskLine() {
  const { ai } = useAppState();
  const on = useSetting("assistant.on").value === "on";
  const hint = useSetting("general.askHintDone");
  if (!ai) return null;
  if (on && ai.models.some((model) => model.purpose === "answers" && model.here)) return <AskBox />;
  return hint.value === "on" ? null : <SetUp onHide={() => hint.set("on")} />;
}

/** Size, licence and memory are said on the next screens, before anything is downloaded. */
function SetUp({ onHide }: { onHide(): void }) {
  const { go } = useApp();
  return (
    <section className="ask-set-up" aria-labelledby="ask-set-up">
      <AskIcon className="icon icon-large" aria-hidden />
      <div>
        <h2 id="ask-set-up">Your files have the answers. Just ask.</h2>
        <p className="muted">Ask questions, summarise folders and organise files in plain language, with sources for every answer.</p>
      </div>
      <div className="buttons">
        <Button look="main" onClick={() => go("ask")}>
          Set up AI
        </Button>
        <Button look="link" onClick={onHide}>
          Not now
        </Button>
      </div>
    </section>
  );
}

function AskBox() {
  const { go, openAsk, openStorage, openSummary } = useApp();
  const { organise } = useAppState();
  const canTalk = useCanTalk();
  const talkKeys = useTalkKeys();
  const [text, setText] = useState("");
  const ask = (event: FormEvent) => {
    event.preventDefault();
    // Always blue and white, so a press with nothing typed goes to where it is typed.
    if (text.trim()) openAsk(text.trim(), false);
    else (event.currentTarget as HTMLFormElement).querySelector("input")?.focus();
  };
  return (
    <section className="ask-line" aria-label="Ask">
      <form className="ask-box" onSubmit={ask}>
        <AskIcon className="icon" aria-hidden />
        <input
          type="text"
          value={text}
          maxLength={MOST_LETTERS}
          aria-label="Ask about your documents, or say what to do"
          placeholder="Ask about your documents, or say what to do"
          onChange={(event) => setText(event.target.value)}
        />
        <button type="submit" className="ask-send">
          Ask
        </button>
      </form>
      <div className="small muted ask-about">
        {READY.map(([Icon, label, question]) => (
          <button key={question} type="button" className="ask-idea" title={question} onClick={() => openAsk(question, false)}>
            <Icon className="icon" aria-hidden />
            <span>{label}</span>
          </button>
        ))}
        {canTalk && <span>Hold {talkKeys} to talk</span>}
      </div>
      {!hasTitleBar() && (
        <div className="buttons">
          <Button icon={FileText} onClick={openSummary}>
            Summarise a folder
          </Button>
          {organise && (
            <Button icon={FolderTree} onClick={() => go("organise")}>
              Organise files
            </Button>
          )}
          <Button icon={Copy} onClick={() => openStorage("duplicates")}>
            Find copies
          </Button>
        </div>
      )}
    </section>
  );
}
