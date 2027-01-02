import { Check } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { useApp, useAppState } from "../../app/context";
import { openJobs } from "../../app/store";
import { toAppError } from "../../bridge/core";
import type { Picture } from "../../bridge/profile";
import { Button, Progress } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";
import { HelloLine, useFirstPassword } from "../privacy/AppLock";
import { KeyGroups } from "../privacy/NewPassword";
import { PictureChoice } from "./PictureChoice";
import { BirthDate, LONGEST_NAME } from "./fields";
import "./profile.css";

type Step = "profile" | "password" | "key";
const STEPS = [
  ["profile", "Profile"],
  ["password", "Password"],
  ["key", "Recovery key"],
] as const;

/**
 * Who uses Neofile, and a password if they want one. Shown once: in the first run, or to somebody who used an earlier
 * version.
 */
export function Setup({ onDone }: { onDone(): void }) {
  const { store } = useApp();
  const { vault } = useAppState();
  const [step, setStep] = useState<Step>("profile");
  const [key, setKey] = useState("");

  const finish = () =>
    void store.attempt(async () => {
      await store.finishSetup();
      onDone();
    });
  const pastProfile = () => (vault?.appLock ? finish() : setStep("password"));

  switch (step) {
    case "profile":
      return <YourProfile key="profile" onNext={pastProfile} />;
    case "password":
      return (
        <Password
          key="password"
          onBack={() => setStep("profile")}
          onSkip={finish}
          onMade={(made) => {
            setKey(made);
            setStep("key");
          }}
        />
      );
    case "key":
      return (
        <Page
          key="key"
          step="key"
          title="Write down your recovery key"
          text={`It opens ${PRODUCT_NAME} when you forget the password.`}
          note="Keep it on paper, away from this PC. It is shown only now."
          actions={
            <Button look="main" onClick={finish}>
              I have written it down
            </Button>
          }
        >
          <KeyGroups shown={key} />
          <HelloLine />
        </Page>
      );
  }
}

type PageProps = {
  step: Step;
  title: string;
  text: string;
  note: string;
  actions: ReactNode;
  onSubmit?: (event: FormEvent) => void;
  children: ReactNode;
};

/** Like the Welcome page: the words and buttons on the left, the fields on the blue side. */
function Page({ step, title, text, note, actions, onSubmit, children }: PageProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  // A new step is a new page, so a screen reader starts at its title. A step with a field starts in that.
  useEffect(() => {
    if (!(document.activeElement instanceof HTMLInputElement)) heading.current?.focus();
  }, []);
  const at = STEPS.findIndex(([name]) => name === step);
  return (
    <main className="profile-page">
      <form onSubmit={onSubmit ?? ((event) => event.preventDefault())}>
        <section className="profile-side">
          <p className="profile-brand">
            <Mark />
            {PRODUCT_NAME}
          </p>
          <div className="profile-words">
            <h1 ref={heading} tabIndex={-1}>
              {title}
            </h1>
            <p className="profile-text muted">{text}</p>
            <p className="small muted">{note}</p>
            <ol className="profile-steps">
              {STEPS.map(([name, label], index) => (
                <li key={name} aria-current={index === at ? "step" : undefined} data-done={index < at || undefined}>
                  <span aria-hidden>{index < at ? <Check /> : index + 1}</span>
                  {label}
                </li>
              ))}
            </ol>
          </div>
          <div className="profile-actions">{actions}</div>
          <IndexProgress />
        </section>
        <div className="profile-fields">
          <div className="profile-column">{children}</div>
        </div>
      </form>
    </main>
  );
}

/** The scan that goes on behind these pages. Nothing when there is none. */
function IndexProgress() {
  const { jobs } = useAppState();
  const job = openJobs(jobs)[0];
  if (jobs.length === 0) return null;
  const paused = job?.state === "paused";
  const done = !job && jobs.every(({ state }) => state === "completed");
  const checked = jobs.filter(({ kind }) => kind === "scan").reduce((total, each) => total + each.filesSeen, 0);
  const title = job ? "Building your index" : done ? "Your index is ready" : "Scan finished";
  return (
    <div className="profile-index small">
      <p>
        <b>{title}</b>
        <span className="muted">{`${formatCount(checked, "file")} checked${paused ? ". Paused" : ""}`}</span>
      </p>
      {(job || done) && <Progress label={title} paused={paused} share={done ? 1 : undefined} />}
    </div>
  );
}

type PasswordProps = { onBack(): void; onSkip(): void; onMade(key: string): void };

function Password({ onBack, onSkip, onMade }: PasswordProps) {
  const { ready, busy, fields, submit } = useFirstPassword(onMade);
  return (
    <Page
      step="password"
      title="Protect it with a password"
      text={`${PRODUCT_NAME} then asks for it at every start and after a time without use, to keep other people out.`}
      note="The password locks this window. It does not encrypt the index or your files."
      onSubmit={submit}
      actions={
        <>
          <Button onClick={onBack}>Back</Button>
          <Button type="submit" look="main" busy={busy} disabled={!ready}>
            Set password
          </Button>
          <Button look="link" onClick={onSkip}>
            Not now
          </Button>
        </>
      }
    >
      <div className="secret-form">{fields}</div>
    </Page>
  );
}

function YourProfile({ onNext }: { onNext(): void }) {
  const { store } = useApp();
  const { profile } = useAppState();
  const [name, setName] = useState(profile?.name ?? "");
  const [birthDate, setBirthDate] = useState(profile?.birthDate ?? null);
  const [picture, setPicture] = useState<Picture | null>(profile?.picture ?? null);
  const [problem, setProblem] = useState<string | null>(null);
  const save = async () => {
    setProblem(null);
    try {
      await store.saveProfile({ name, birthDate, picture });
      onNext();
    } catch (error) {
      setProblem(toAppError(error).message);
    }
  };
  return (
    <Page
      step="profile"
      title="Set up your profile"
      text="It stays on this PC and is sent nowhere."
      note="You can change it later in Settings."
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
      actions={
        <>
          <Button type="submit" look="main" disabled={name.trim() === ""}>
            Continue
          </Button>
          {/* Nothing that was typed is kept. */}
          <Button look="link" onClick={onNext}>
            Not now
          </Button>
        </>
      }
    >
      <PictureChoice name={name} value={picture} onChange={setPicture}>
        <label className="secret-field">
          Your name
          <input
            type="text"
            // oxlint-disable-next-line jsx-a11y/no-autofocus -- the first thing to do on this page
            autoFocus
            autoComplete="off"
            spellCheck={false}
            maxLength={LONGEST_NAME}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </label>
        <div className="secret-field">
          <label htmlFor="birth-date">Date of birth (optional)</label>
          <BirthDate id="birth-date" value={birthDate} onChange={setBirthDate} />
        </div>
      </PictureChoice>
      <p className="problem" role="alert">
        {problem}
      </p>
    </Page>
  );
}
