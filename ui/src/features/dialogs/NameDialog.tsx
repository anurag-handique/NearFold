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
  save(name: string): Promise<unknown>;
  onDone(): void;
  onClose(): void;
};

/** Asks for a name. It stays open when the name is refused, with the reason. */
export function NameDialog({ title, text, action, name: before = "", save, onDone, onClose }: NameDialogProps) {
  const { store } = useApp();
  const [name, setName] = useState(before);
  const [problem, setProblem] = useState<string | null>(null);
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
            <input value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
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
