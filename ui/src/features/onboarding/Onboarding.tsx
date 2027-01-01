import { Folder, Lock, Pause, Plus, Search, Shield, ShieldCheck, SlidersHorizontal } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import type { ScanJob } from "../../bridge/types";
import { useApp, useAppState, useKeys } from "../../app/context";
import { openJobs } from "../../app/store";
import { Button, Line, Panel, Progress } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";

type Step = "welcome" | "start" | "folders" | "scanning";

/** Shown once, before the first scan. */
export function Onboarding({ onDone }: { onDone(): void }) {
  const [step, setStep] = useState<Step>("welcome");
  const { store } = useApp();
  const { roots } = useAppState();

  const startScan = () => {
    void store.setSetting("general.welcomeDone", "on");
    void store.scan(roots.map((root) => root.id));
    setStep("scanning");
  };

  switch (step) {
    case "welcome":
      return <Welcome onNext={() => setStep("start")} />;
    case "start":
      return <GetStarted onBack={() => setStep("welcome")} onNext={() => setStep("folders")} />;
    case "folders":
      return <ChooseFolders onBack={() => setStep("start")} onStart={startScan} />;
    case "scanning":
      return <FirstScan onDone={onDone} />;
  }
}

type StepProps = { title: string; intro: string; mark?: "large" | "small"; children: ReactNode };

function StepPage({ title, intro, mark, children }: StepProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  // A new step is a new page, so a screen reader starts at its title.
  useEffect(() => heading.current?.focus(), []);
  return (
    <main className={mark === "large" ? "step step-welcome" : "step"}>
      <div className="step-content">
        {mark && <Mark />}
        <h1 ref={heading} tabIndex={-1}>
          {title}
        </h1>
        <p className="step-intro muted">{intro}</p>
        {children}
      </div>
    </main>
  );
}

function Welcome({ onNext }: { onNext(): void }) {
  return (
    <StepPage mark="large" title={`Welcome to ${PRODUCT_NAME}`} intro="Find any file on this PC by its name or the words inside it.">
      <Panel>
        <Line icon={Search} title="Search in one place" detail="PDFs, Office files, photos and code" />
        <Line icon={SlidersHorizontal} title="Narrow it down" detail="Filter by type, size, date and folder" />
        <Line
          icon={ShieldCheck}
          title="Private by design"
          detail="Your files never leave this PC. No account needed."
        />
      </Panel>
      <div className="step-footer">
        <p className="small muted">Free and open source</p>
        <Button look="main" onClick={onNext}>
          Get started
        </Button>
      </div>
    </StepPage>
  );
}

const steps = (search: string) => [
  ["Choose folders", `${PRODUCT_NAME} reads only the folders you add`],
  ["Let it scan", "It builds a private index on this PC. You can keep working."],
  ["Search", `Press ${search} and type a few letters`],
];

function GetStarted({ onBack, onNext }: { onBack(): void; onNext(): void }) {
  const { show } = useKeys();
  return (
    <StepPage title="Get started" intro="Three short steps. You can change everything later in Settings.">
      <ol className="panel steps">
        {steps(show("search")).map(([title, detail], index) => (
          <li key={title} className="line">
            <span className="step-number" aria-hidden>
              {index + 1}
            </span>
            <div className="line-text">
              <div>{title}</div>
              <p className="small muted">{detail}</p>
            </div>
          </li>
        ))}
      </ol>
      <p className="with-icon small muted">
        <Lock className="icon" aria-hidden />
        Nothing is moved, renamed or deleted without your approval.
      </p>
      <div className="step-footer">
        <Button onClick={onBack}>Back</Button>
        <Button look="main" onClick={onNext}>
          Continue
        </Button>
      </div>
    </StepPage>
  );
}

function ChooseFolders({ onBack, onStart }: { onBack(): void; onStart(): void }) {
  const { store } = useApp();
  const { roots, texts, organise } = useAppState();
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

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

  return (
    <StepPage
      mark="small"
      title="Choose the folders to search"
      intro={`${PRODUCT_NAME} reads only the folders you add. ${organise ? "It moves files only after you approve it, and deletes nothing." : "It won’t move, rename or delete anything."}`}
    >
      <Panel>
        {roots.map((root) => (
          <Line key={root.id} icon={Folder} title={<span className="path">{root.displayPath}</span>}>
            <Button
              look="link"
              disabled={busy}
              aria-label={`Remove ${root.displayPath}`}
              onClick={() => void run(() => store.removeFolder(root.id))}
            >
              Remove
            </Button>
          </Line>
        ))}
        <div className="line">
          <Button icon={Plus} disabled={busy} onClick={() => void run(() => store.addFolder())}>
            Add folder
          </Button>
        </div>
      </Panel>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      <p className="small muted">System, program and cache folders are skipped. You can change this in Settings.</p>
      <p className="with-icon small muted">
        <Lock className="icon" aria-hidden />
        {texts
          ? "The index is stored on this PC and is not encrypted. It holds file names and the text of documents, so that both can be searched."
          : "The index is stored on this PC and is not encrypted."}
      </p>
      <div className="step-footer">
        <Button onClick={onBack}>Back</Button>
        <Button look="main" disabled={busy || roots.length === 0} onClick={onStart}>
          Start scan
        </Button>
      </div>
    </StepPage>
  );
}

const ENDED: Partial<Record<ScanJob["state"], string>> = {
  completed: "Your folders are ready to search.",
  cancelled: "The scan was cancelled. What it found so far can be searched.",
  failed: "The scan could not finish. What it found so far can be searched.",
};

function FirstScan({ onDone }: { onDone(): void }) {
  const { jobs, notice } = useAppState();
  const { show } = useKeys();
  const job = openJobs(jobs)[0];
  // Reading the text of the same files afterwards does not count them again.
  const checked = jobs.filter(({ kind }) => kind === "scan").reduce((total, each) => total + each.filesSeen, 0);
  const working = job !== undefined;
  const ended = notice?.kind === "error" ? notice.text : ENDED[jobs.find((each) => each.state === "failed")?.state ?? jobs[0]?.state ?? "failed"];
  return (
    <StepPage
      mark="small"
      title={working ? "Scanning your folders" : "Scan finished"}
      intro={working ? "You can start searching now. Results grow as the scan runs." : (ended ?? "")}
    >
      {working && <Progress label="Scanning your folders" paused={job?.state === "paused"} />}
      <p className="small muted step-count">{formatCount(checked, "file")} checked</p>
      <Panel>
        <Line icon={Search} title="Search from anywhere in the app" detail={`Press ${show("search")}`} />
        <Line icon={Shield} title="Your files are only read" detail="Nothing is moved or changed" />
        <Line icon={Pause} title="Pause when you need to" detail={`Press ${show("pause")}, and again to carry on`} />
      </Panel>
      <div className="step-footer">
        <Button look="main" onClick={onDone}>
          Go to Overview
        </Button>
      </div>
    </StepPage>
  );
}
