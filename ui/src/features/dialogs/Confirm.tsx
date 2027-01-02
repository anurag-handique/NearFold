import { useEffect, useRef, useState, type ReactNode } from "react";
import { toAppError } from "../../bridge/core";
import { Button, Progress } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";

type ConfirmProps = {
  title: string;
  text: string;
  action: string;
  look?: "danger" | "main";
  wide?: boolean;
  /** False while nothing is chosen. */
  ready?: boolean;
  run(): Promise<unknown>;
  /** Stops `run`. Without it, a running action cannot be cancelled. */
  stop?(): void;
  onClose(): void;
  children?: ReactNode;
};

/** The button says what will happen, and the text says what stays safe. */
export function Confirm({ title, text, action, look = "danger", wide = false, ready = true, run, stop, onClose, children }: ConfirmProps) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  const close = () => {
    if (busy) stop?.();
    onClose();
  };
  const confirm = async () => {
    setBusy(true);
    setProblem(null);
    try {
      await run();
      // Closed by hand, another dialog may be open by now.
      if (open.current) onClose();
    } catch (error) {
      setProblem(toAppError(error).message);
      setBusy(false);
    }
  };
  return (
    <Dialog wide={wide} title={title} onClose={close}>
      <p className="muted">{text}</p>
      {children}
      {busy && stop && <Progress label={title} paused={false} />}
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-footer">
        <Button disabled={busy && !stop} onClick={close}>
          Cancel
        </Button>
        <Button look={look} busy={busy && !stop} disabled={busy || !ready} onClick={() => void confirm()}>
          {action}
        </Button>
      </div>
    </Dialog>
  );
}
