import { MessageCircleQuestionMark } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import { Button } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { useCanTalk } from "../voice/use-talk";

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
      <MessageCircleQuestionMark className="icon icon-large" aria-hidden />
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
  const { openAsk } = useApp();
  const { texts } = useAppState();
  const canTalk = useCanTalk();
  const [text, setText] = useState("");
  const ask = (event: FormEvent) => {
    event.preventDefault();
    if (text.trim()) openAsk(text.trim(), false);
  };
  return (
    <section aria-label="Ask">
      <form className="ask-box" onSubmit={ask}>
        <MessageCircleQuestionMark className="icon" aria-hidden />
        <input
          type="text"
          value={text}
          maxLength={MOST_LETTERS}
          aria-label="Ask about your documents, or say what to do"
          placeholder="Ask about your documents, or say what to do"
          onChange={(event) => setText(event.target.value)}
        />
        <Button look="main" type="submit" disabled={!text.trim()}>
          Ask
        </Button>
      </form>
      <p className="small muted ask-about">
        {texts && <span>{`Answers from ${formatCount(texts.read, "document")}, on this PC`}</span>}
        {canTalk && <span>Hold Ctrl+Space to talk</span>}
      </p>
    </section>
  );
}
