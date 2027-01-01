import { Lock } from "lucide-react";
import { useState } from "react";
import { useApp, useAppState } from "../../app/context";
import { toAppError } from "../../bridge/core";
import type { Picture } from "../../bridge/profile";
import { Button, Panel } from "../../shared/controls";
import { PRODUCT_NAME } from "../../shared/product";
import { StepPage } from "../onboarding/StepPage";
import { HelloLine, KEY_TEXT, NewPasswordForm } from "../privacy/AppLock";
import { KeyGroups } from "../privacy/NewPassword";
import { Avatar } from "./Avatar";
import { PictureChoice } from "./PictureChoice";
import { BirthDate, LONGEST_NAME } from "./fields";

type SetupProps = { /** Missing when nothing comes before. */ onBack?: (() => void) | undefined; onDone(): void };

/** Who uses Nearfold, and a password if they want one. Shown once: after Welcome, or to somebody who used an earlier version. */
export function Setup({ onBack, onDone }: SetupProps) {
  const { store } = useApp();
  const { vault } = useAppState();
  const [step, setStep] = useState<"profile" | "password" | "key">("profile");
  const [key, setKey] = useState("");

  const finish = () =>
    void store.attempt(async () => {
      await store.finishSetup();
      onDone();
    });

  switch (step) {
    case "profile":
      return <YourProfile key="profile" onBack={onBack} onNext={() => (vault?.appLock ? finish() : setStep("password"))} />;
    case "password":
      return (
        <StepPage
          key="password"
          mark="small"
          title="Protect it with a password"
          intro={`${PRODUCT_NAME} then asks for it at every start and after a time without use, to keep other people out.`}
        >
          <NewPasswordForm
            onMade={(made) => {
              setKey(made);
              setStep("key");
            }}
          >
            {(ready) => (
              <>
                <p className="with-icon small muted">
                  <Lock className="icon" aria-hidden />
                  The password locks this window. It does not encrypt the index or your files.
                </p>
                <div className="step-footer">
                  <Button onClick={() => setStep("profile")}>Back</Button>
                  <Button onClick={finish}>Not now</Button>
                  <Button type="submit" look="main" disabled={!ready}>
                    Set password
                  </Button>
                </div>
              </>
            )}
          </NewPasswordForm>
        </StepPage>
      );
    case "key":
      return (
        <StepPage key="key" mark="small" title="Write down your recovery key" intro={KEY_TEXT}>
          <Panel>
            <div className="line">
              <KeyGroups shown={key} />
            </div>
            <HelloLine />
          </Panel>
          <div className="step-footer">
            <Button look="main" onClick={finish}>
              I have written it down
            </Button>
          </div>
        </StepPage>
      );
  }
}

function YourProfile({ onBack, onNext }: { onBack: (() => void) | undefined; onNext(): void }) {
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
    <StepPage mark="small" title="Set up your profile" intro="It stays on this PC and is sent nowhere. You can change it later in Settings.">
      <form
        className="profile-form"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <Panel>
          <div className="profile-who">
            <Avatar who={{ name, picture }} size="large" />
            <div className="secret-form">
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
            </div>
          </div>
          <div className="line">
            <PictureChoice name={name} value={picture} onChange={setPicture} />
          </div>
        </Panel>
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="step-footer">
          {onBack && <Button onClick={onBack}>Back</Button>}
          <Button type="submit" look="main" disabled={name.trim() === ""}>
            Continue
          </Button>
        </div>
      </form>
    </StepPage>
  );
}
