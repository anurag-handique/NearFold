import { useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import type { SecretKind } from "../../bridge/vault";
import { Button } from "../../shared/controls";
import "./vault.css";

type FieldProps = { label: string; value: string; onChange(value: string): void; kind?: SecretKind; isNew?: boolean; focus?: boolean };

export function SecretField({ label, value, onChange, kind = "password", isNew, focus }: FieldProps) {
  return (
    <label className="secret-field">
      {label}
      <input
        type={kind === "password" ? "password" : "text"}
        value={value}
        autoComplete={kind === "password" ? (isNew ? "new-password" : "current-password") : "off"}
        spellCheck={false}
        // oxlint-disable-next-line jsx-a11y/no-autofocus -- the one thing to do in this dialog
        autoFocus={focus}
        onChange={(event) => onChange(event.target.value)}
      />
    </label>
  );
}

type FormProps = {
  action: string;
  /** Throws an `AppError` when it does not open. */
  run(kind: SecretKind, secret: string): Promise<void>;
  /** Fields between the secret and the button. */
  children?: ReactNode;
  ready?: boolean;
  /** Only the password is any use here. */
  passwordOnly?: boolean;
  onCancel?(): void;
};

/** What was typed, the password or the recovery key, and how opening with it went. */
export function useSecret(run: FormProps["run"]) {
  const [kind, setKind] = useState<SecretKind>("password");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const submit = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await run(kind, secret);
    } catch (error) {
      setProblem(toAppError(error).message);
    }
    setBusy(false);
  };
  const other: SecretKind = kind === "password" ? "recovery" : "password";
  const swap = () => {
    setKind(other);
    setSecret("");
    setProblem(null);
  };
  return { kind, other, swap, secret, setSecret, busy, problem, submit };
}

/** Asks for the password, or for the recovery key when the password is lost. */
export function SecretForm({ action, run, children, ready = true, passwordOnly, onCancel }: FormProps) {
  const { kind, other, swap, secret, setSecret, busy, problem, submit } = useSecret(run);
  return (
    <form
      className="secret-form"
      onSubmit={(event) => {
        event.preventDefault();
        void submit();
      }}
    >
      <SecretField key={kind} focus kind={kind} label={kind === "password" ? "Password" : "Recovery key"} value={secret} onChange={setSecret} />
      {children}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        {!passwordOnly && (
          <Button
            look="link"
            className="secret-other"
            onClick={swap}
          >
            {other === "recovery" ? "Use the recovery key" : "Use the password"}
          </Button>
        )}
        {onCancel && <Button onClick={onCancel}>Cancel</Button>}
        <Button type="submit" look="main" busy={busy} disabled={busy || !ready || secret === ""}>
          {action}
        </Button>
      </div>
    </form>
  );
}
