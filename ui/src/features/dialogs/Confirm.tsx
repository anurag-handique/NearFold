import { useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";

type ConfirmProps = {
  title: string;
  text: string;
  action: string;
  look?: "danger" | "main";
  wide?: boolean;
  run(): Promise<unknown>;
  onClose(): void;
  children?: ReactNode;
};

/** The button says what will happen, and the text says what stays safe. */
export function Confirm({ title, text, action, look = "danger", wide = false, run, onClose, children }: ConfirmProps) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const confirm = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await run();
      onClose();
    } catch (error) {
      setProblem(toAppError(error).message);
      setBusy(false);
    }
  };
  return (
    <Dialog wide={wide} title={title} onClose={onClose}>
      <p className="muted">{text}</p>
      {children}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button look={look} disabled={busy} onClick={() => void confirm()}>
          {action}
        </Button>
      </div>
    </Dialog>
  );
}
