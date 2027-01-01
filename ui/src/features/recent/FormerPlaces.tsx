import { ArrowLeft, CircleCheck, Clock, FileQuestionMark, Folder, Search, TriangleAlert, X, type LucideIcon } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import type { FormerPlace } from "../../bridge/types";
import { Button, Message, Progress, Status } from "../../shared/controls";
import { FileIcon } from "../../shared/file-types";
import { formatCount, formatWhen } from "../../shared/format";
import { PRODUCT_NAME } from "../../shared/product";
import { useFileActions } from "../files/use-file-actions";
import "./former.css";

const HOW_SURE: Record<FormerPlace["files"][number]["howSure"], string> = {
  followed: "",
  sameFile: "Very likely this file, in another folder.",
  sameContents: "Same contents. It can also be a copy that was always there.",
  sameNameSizeAndDate: "Same name, size and date. Likely, but not proven.",
};

const GONE = "It may be deleted, skipped, or outside your folders.";

/** What happened, in the few words of a list. */
function outcome({ now, displayFolder, files }: FormerPlace): { tone: "good" | "warning" | "plain"; words: string } {
  if (files.length === 0) return { tone: "plain", words: "Not listed" };
  if (now !== "moved") return { tone: "warning", words: "Maybe moved" };
  return { tone: "good", words: files.every(({ file }) => file.displayFolder === displayFolder) ? "Renamed" : "Moved" };
}

const extension = (name: string) => (name.includes(".") ? name.slice(name.lastIndexOf(".") + 1).toLowerCase() : "");

/** Where files were, from what earlier scans noticed. It brings nothing back. The store keeps the answer, so it is still here after a look at another screen. */
export function FormerPlaces({ onClose }: { onClose(): void }) {
  const { store, openSettings } = useApp();
  const { looking, revision } = useAppState();
  const remember = useSetting("privacy.rememberMoved").value;
  const [text, setText] = useState(looking?.text ?? "");
  const box = useRef<HTMLInputElement>(null);
  const busy = looking?.state === "looking";
  const name = text.trim();
  // The same question has the same answer until the index changes.
  const answered = looking?.state === "done" && looking.text === name && looking.revision === revision;

  useEffect(() => {
    if (looking && !busy && !looking.seen) store.sawLooking();
  }, [store, looking, busy]);

  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (name !== "" && !busy && !answered) void store.look(name);
  };
  return (
    <div className="page former">
      <div>
        <div className="with-icon">
          <Button look="icon" icon={ArrowLeft} aria-label="Back to the files" onClick={onClose} />
          <h1>Where did my file go?</h1>
        </div>
        <p className="muted">{`Uses what ${PRODUCT_NAME} noticed during earlier scans. It cannot recover deleted files.`}</p>
      </div>
      {remember === "off" ? (
        <Message icon={FileQuestionMark} title="Old places are not remembered" text="Switch on “Remember where files were” to use this from the next scan on.">
          <Button onClick={() => openSettings("privacy")}>Open Settings</Button>
        </Message>
      ) : (
        <>
          <form className="former-form" onSubmit={onSubmit}>
            <div className="search-box">
              <Search className="icon" aria-hidden />
              <input
                ref={box}
                type="text"
                aria-label="Name, or part of a name"
                placeholder="Name of the missing file, or part of it"
                spellCheck={false}
                autoComplete="off"
                maxLength={200}
                value={text}
                onChange={(event) => setText(event.target.value)}
              />
              {text && (
                <Button
                  look="icon"
                  icon={X}
                  aria-label="Clear the name"
                  onClick={() => {
                    setText("");
                    box.current?.focus();
                  }}
                />
              )}
            </div>
            <Button look="main" type="submit" disabled={name === "" || busy || answered}>
              {busy ? "Looking…" : "Look"}
            </Button>
          </form>
          <Answer />
        </>
      )}
    </div>
  );
}

function Answer() {
  const { looking } = useAppState();
  if (!looking) return null;
  const { text, state, places, problem } = looking;
  if (state === "looking") {
    return (
      <section className="former-wait">
        <h2>{`Looking for “${text}”`}</h2>
        <Progress label={`Looking for ${text}`} paused={false} />
        <p className="small muted">You can go to another screen. The answer waits for you here.</p>
      </section>
    );
  }
  if (state === "failed") return <Message icon={TriangleAlert} tone="warning" title="This could not be read" text={problem} />;
  if (places.length === 0) {
    return (
      <Message
        icon={FileQuestionMark}
        title={`Nothing noticed about “${text}”`}
        text="No scan has seen a file with this name move, get a new name or go away. Check the spelling, or try a shorter part of the name."
      />
    );
  }
  // A new answer starts at its first file.
  return <Places key={`${text}/${looking.revision}`} text={text} places={places} />;
}

function Places({ text, places }: { text: string; places: readonly FormerPlace[] }) {
  const formats = useFormats();
  const [chosen, setChosen] = useState(0);
  const id = useId();
  const place = places[chosen];
  return (
    <div className="former-answer">
      <section aria-labelledby={id}>
        <header className="former-head">
          <h2 id={id}>Files</h2>
          <output className="small muted">{`${formatCount(places.length, "file")} noticed for “${text}”`}</output>
        </header>
        <ul className="former-list">
          {places.map((each, index) => {
            const { tone, words } = outcome(each);
            return (
              <li key={`${each.displayFolder}/${each.name}/${each.noticedMs}`}>
                <button type="button" className="line item" aria-current={index === chosen ? "true" : undefined} onClick={() => setChosen(index)}>
                  <FileIcon extension={extension(each.name)} />
                  <span className="line-text">
                    <strong className="path">{each.name}</strong>
                    <span className="small muted">{`Noticed ${formatWhen(each.noticedMs, formats)}`}</span>
                  </span>
                  <Status tone={tone}>{words}</Status>
                </button>
              </li>
            );
          })}
        </ul>
      </section>
      {place && <Story place={place} />}
    </div>
  );
}

/** What is known about one file, in the order in which it happened. */
function Story({ place: { name, displayFolder, noticedMs, now, files } }: { place: FormerPlace }) {
  const actions = useFileActions();
  const formats = useFormats();
  const id = useId();
  return (
    <section className="former-story" aria-labelledby={id}>
      <h2 id={id} className="path">
        {name}
      </h2>
      <ol>
        <Step icon={Folder} title="Was in">
          <span className="path">{displayFolder}</span>
        </Step>
        <Step icon={Clock} title="A scan noticed the change">
          <span className="former-when">{formatWhen(noticedMs, formats)}</span>
        </Step>
        {files.length === 0 && (
          <Step icon={FileQuestionMark} title="No longer listed">
            <span>{GONE}</span>
          </Step>
        )}
        {files.map(({ file, howSure }) => (
          <Step
            key={file.id}
            icon={howSure === "followed" ? CircleCheck : TriangleAlert}
            tone={howSure === "followed" ? "good" : "warning"}
            title={now === "moved" ? "Now in" : "May be in"}
          >
            <span className="path">{file.displayFolder}</span>
            {file.name !== name && (
              <>
                <span className="small muted">{now === "moved" ? "With the new name" : "With the name"}</span>
                <span className="path">{file.name}</span>
              </>
            )}
            {HOW_SURE[howSure] && <span className="small muted">{HOW_SURE[howSure]}</span>}
            <div className="buttons">
              <Button look={files.length === 1 ? "main" : "normal"} aria-label={`Open ${file.name}`} onClick={() => void actions.open(file)}>
                Open
              </Button>
              <Button aria-label={`Show ${file.name} in its folder`} onClick={() => void actions.reveal(file)}>
                Show in folder
              </Button>
            </div>
          </Step>
        ))}
      </ol>
    </section>
  );
}

function Step({ icon: Icon, tone, title, children }: { icon: LucideIcon; tone?: "good" | "warning"; title: string; children: ReactNode }) {
  return (
    <li data-tone={tone}>
      <Icon className="icon" aria-hidden />
      <div>
        <span className="small muted">{title}</span>
        {children}
      </div>
    </li>
  );
}
