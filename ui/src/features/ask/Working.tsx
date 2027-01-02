import { useState } from "react";
import type { AiWork } from "../../bridge/types";
import { Button, Progress } from "../../shared/controls";
import { Thinking } from "./Thinking";

type WorkingProps = { work: AiWork | null; problem: string | null; /** Left out where the place to write has the Stop button. */ onStop?: (() => void) | undefined };

/** What the model is doing, or why it did not work. Nothing once there is a result. */
export function Working({ work, problem, onStop }: WorkingProps) {
  const [stopped, setStopped] = useState(false);
  // Something new has been started since.
  if (stopped && work) setStopped(false);
  const failed = problem ?? work?.problem;
  if (failed) {
    return (
      <p className="problem" role="alert">
        {failed}
      </p>
    );
  }
  if (!work && stopped) {
    return (
      <output className="muted">Stopped. The model is no longer working on this, and nothing was changed.</output>
    );
  }
  if (!work || work.state === "done") return null;
  const steps = work.total > 1;
  return (
    <div aria-live="polite">
      <div className="spread">
        <Thinking key={work.state} words={work.state === "starting" ? ["Warming up"] : ["Reading", "Thinking", "Writing"]} />
        {onStop && (
          <Button
            small
            onClick={() => {
              setStopped(true);
              onStop();
            }}
          >
            Stop
          </Button>
        )}
      </div>
      {steps && <Progress label="Working" paused={false} share={work.done / work.total} />}
    </div>
  );
}
