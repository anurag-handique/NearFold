import type { AiWork } from "../../bridge/types";
import { Button, Progress } from "../../shared/controls";

type WorkingProps = { work: AiWork | null; problem: string | null; onStop(): void };

/** What the model is doing, or why it did not work. Nothing once there is a result. */
export function Working({ work, problem, onStop }: WorkingProps) {
  const failed = problem ?? work?.problem;
  if (failed) {
    return (
      <p className="problem" role="alert">
        {failed}
      </p>
    );
  }
  if (!work || work.state === "done") return null;
  const steps = work.total > 1;
  return (
    <div aria-live="polite">
      <div className="spread">
        <p className="muted">
          {work.state === "starting" ? "Opening the model. This takes a while the first time…" : "The model on this PC is reading…"}
        </p>
        <Button small onClick={onStop}>
          Stop
        </Button>
      </div>
      <Progress label="Working" paused={false} share={steps ? work.done / work.total : undefined} />
    </div>
  );
}
