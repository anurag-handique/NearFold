import { useState, type FormEvent } from "react";
import { useApp } from "../../app/context";
import { Button } from "../../shared/controls";
import { Dialog } from "../../shared/Dialog";

type NameDialogProps = {
  title: string;
  /** What the name is for, in a few words. */
  text?: string;
  action: string;
  name?: string;
  /** For names that can't have every character. */
  only?: { keep(text: string): string; rule: string; max: number };
  save(name: string): Promise<unknown>;
  onDone(): void;
  onClose(): void;
};

/** Asks for a name. It stays open when the name is refused, with the reason. */
export function NameDialog({ title, text, action, name: before = "", only, save, onDone, onClose }: NameDialogProps) {
  const { store } = useApp();
  const [name, setName] = useState(before);
  const [problem, setProblem] = useState<string | null>(null);
  const onType = (typed: string) => {
    const kept = only ? only.keep(typed) : typed;
    setName(kept);
    setProblem(only && kept !== typed ? only.rule : null);
  };
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    save(name).then(
      () => {
        onClose();
        onDone();
      },
      (error: unknown) => setProblem(store.explain(error).message),
    );
  };
  return (
    <Dialog title={title} onClose={onClose}>
      <form onSubmit={onSubmit}>
        {text && <p className="muted">{text}</p>}
        <div className="fields">
          <label>
            Name
            <input value={name} maxLength={only ? Math.max(only.max, before.length) : 80} onChange={(event) => onType(event.target.value)} />
          </label>
        </div>
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-footer">
          <Button onClick={onClose}>Cancel</Button>
          <Button look="main" type="submit" disabled={name.trim() === ""}>
            {action}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
