import { FolderPlus, Lock, Search, ShieldCheck, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import type { ScanJob } from "../../bridge/types";
import { useApp, useAppState } from "../../app/context";
import { openJobs } from "../../app/store";
import { Button, Line, Panel, Progress } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import { Setup as ProfileSetup } from "../profile/Setup";
import { FolderIcon } from "./pictures";
import { Setup } from "./Setup";
import { Tour } from "./Tour";
import { AskIcon } from "../../shared/ask-icon";

export type Step = "welcome" | "start" | "folders" | "profile" | "scanning";

/**
 * Whether the first run asks for folders. Hidden for now: folders are added on the Overview, where the first run ends.
 * When true, the folder choice and the first scan come back. The tests of those pages set it.
 */
export const firstRun = { folders: false };

/**
 * Shown once. With the folder choice, the profile is asked for while the first scan runs. `again` and `from` are for
 * development: one asks for the profile even if there is one, the other starts at a later page.
 */
export function Onboarding({ again, from = "welcome", onDone }: { again: boolean; from?: Step; onDone(): void }) {
  const [step, setStep] = useState<Step>(from);
  // Going back shows the page as it was left, not its animation from the start.
  const [cameBack, setCameBack] = useState(false);
  const { store } = useApp();
  const { roots, profile } = useAppState();

  const go = (next: Step, back = false) => {
    setCameBack(back);
    setStep(next);
  };

  const last = firstRun.folders ? () => setStep("scanning") : onDone;
  const toProfile = () => {
    void store.setSetting("general.welcomeDone", "on");
    if (profile?.finished && !again) last();
    else setStep("profile");
  };
  const startScan = () => {
    void store.scan(roots.map((root) => root.id));
    toProfile();
  };

  switch (step) {
    case "welcome":
      return <Tour seen={cameBack} onNext={() => go("start")} />;
    case "start":
      return <Setup from={cameBack ? 2 : 0} onBack={() => go("welcome", true)} onNext={firstRun.folders ? () => go("folders") : toProfile} nextName={firstRun.folders ? "Choose folders" : "Continue"} />;
    case "folders":
      return <ChooseFolders onBack={() => go("start", true)} onStart={startScan} />;
    case "profile":
      return <ProfileSetup onDone={last} />;
    case "scanning":
      return <FirstScan onDone={onDone} />;
  }
}

/** A new step is a new page, so a screen reader starts at its title. */
function Title({ children }: { children: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <h1 ref={heading} tabIndex={-1}>
      {children}
    </h1>
  );
}

/** What the app does, for someone who is about to choose folders. */
export function Promises() {
  return (
    <Panel>
      <Line icon={Search} title="Unified search" detail="Documents, spreadsheets, presentations, photos and code in one place" />
      <Line
        icon={AskIcon}
        title="AI assistant"
        detail="Ask questions, summarise documents and organise files in plain language"
      />
      <Line icon={SlidersHorizontal} title="Precise filters" detail="Refine results by type, size, date and folder" />
      <Line
        icon={ShieldCheck}
        title="Private by design"
        detail="Your files and their index stay on this PC. No account required."
      />
    </Panel>
  );
}

/** More folders than this are a list that scrolls by itself, so that the title and the buttons stay in place. */
const AS_PICTURES = 7;

function ChooseFolders({ onBack, onStart }: { onBack(): void; onStart(): void }) {
  const { store } = useApp();
  const { roots, texts } = useAppState();
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const many = roots.length > AS_PICTURES;
  const list = useRef<HTMLUListElement>(null);
  const newest = useRef(0);
  // Folders are in order of their path, so a new one can be anywhere in a long list. After a removal the list stays where it is.
  useEffect(() => {
    const last = Math.max(0, ...roots.map(({ id }) => id));
    if (last > newest.current && newest.current > 0) list.current?.children[roots.findIndex(({ id }) => id === last)]?.scrollIntoView({ block: "nearest" });
    newest.current = Math.max(last, newest.current);
  }, [roots]);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setProblem(null);
    try {
      await action();
    } catch (error) {
      setProblem(toAppError(error).message);
    }
    setBusy(false);
  };
  const add = () => void run(async () => setProblem((await store.addFolders()).problem));

  return (
    <main className="centred">
      <Title>Choose your folders</Title>
      <p className="centred-intro muted">{`${PRODUCT_NAME} opens only the folders you add.`}</p>
      {many && (
        <div className="chosen-head">
          <b>{formatCount(roots.length, "folder")}</b>
          <Button icon={FolderPlus} disabled={busy} onClick={add}>
            Add folders
          </Button>
        </div>
      )}
      <ul ref={list} className={many ? "chosen-many" : "chosen"}>
        {roots.map(({ id, displayPath }) => (
          <li key={id}>
            <FolderIcon />
            <b>{folderName(displayPath)}</b>
            <span className="path small muted" title={displayPath}>
              {displayPath}
            </span>
            <Button
              look="icon"
              icon={X}
              className="chosen-remove"
              disabled={busy}
              aria-label={`Remove ${displayPath}`}
              title="Remove"
              onClick={() => void run(() => store.removeFolder(id))}
            />
          </li>
        ))}
        {!many && (
          <li>
            <button type="button" className="chosen-add" disabled={busy} onClick={add}>
              <span>
                <FolderPlus className="icon" aria-hidden />
              </span>
              <b>Add folders</b>
            </button>
          </li>
        )}
      </ul>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      <p className="with-icon small muted">
        <Lock className="icon" aria-hidden />
        {`The index holds file names${texts ? " and document text" : ""}. It stays on this PC and is not encrypted.`}
      </p>
      <div className="setup-footer">
        <Button onClick={onBack}>Back</Button>
        <Button look="main" disabled={busy || roots.length === 0} onClick={onStart}>
          Start
        </Button>
      </div>
    </main>
  );
}

/** The last part of a path, or all of it for a drive. */
function folderName(path: string): string {
  return path.split(/[\\/]/).findLast(Boolean) ?? path;
}

const ENDED: Partial<Record<ScanJob["state"], string>> = {
  completed: "Your folders are indexed and ready to search.",
  cancelled: "The scan was cancelled. Files indexed so far are ready to search.",
  failed: "The scan could not be completed. Files indexed so far are ready to search.",
};

function FirstScan({ onDone }: { onDone(): void }) {
  const { store } = useApp();
  const { jobs, notice } = useAppState();
  const job = openJobs(jobs)[0];
  // Reading the text of the same files afterwards does not count them again.
  const checked = jobs.filter(({ kind }) => kind === "scan").reduce((total, each) => total + each.filesSeen, 0);
  const working = job !== undefined;
  const paused = job?.state === "paused";
  const state = jobs.find((each) => each.state === "failed")?.state ?? jobs[0]?.state ?? "failed";
  const completed = !working && notice?.kind !== "error" && state === "completed";
  const ended = notice?.kind === "error" ? notice.text : (ENDED[state] ?? "");
  return (
    <main className="centred">
      <Mark />
      <Title>{working ? "Building your index" : completed ? "Your index is ready" : "Scan finished"}</Title>
      <p className="centred-intro muted">{working ? "You can start searching now." : ended}</p>
      <div className="centred-progress">
        {/* How many files there are is known only at the end, so until then there is no percentage. */}
        {working && <Progress label="Building your index" paused={paused} />}
        {completed && <Progress label="Building your index" paused={false} share={1} />}
      </div>
      <p className="small muted">{`${formatCount(checked, "file")} checked${paused ? ". Paused" : ""}`}</p>
      <div className="setup-footer">
        {working && <Button onClick={() => void store.pauseOrResume()}>{paused ? "Resume" : "Pause"}</Button>}
        <Button look="main" onClick={onDone}>
          Go to Overview
        </Button>
      </div>
    </main>
  );
}
