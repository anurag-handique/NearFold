import { useCallback, useState } from "react";
import { useApp } from "../../app/context";
import type { Core } from "../../bridge/core";
import type { Deadlines } from "../../bridge/documents";
import { Button, Panel } from "../../shared/controls";
import { useAnswer } from "../use-answer";
import { dayText, Source } from "./shared";

/** Asks again after the person changed something. */
function useAsked<T>(ask: (core: Core) => Promise<T>) {
  const { store } = useApp();
  const [round, setRound] = useState(0);
  const again = useCallback((core: Core) => (round >= 0 ? ask(core) : ask(core)), [ask, round]);
  const answer = useAnswer(again);
  const change = (action: () => Promise<void>) =>
    store.attempt(async () => {
      await action();
      setRound((value) => value + 1);
    });
  return { ...answer, change, core: store.core };
}

const askDated = (core: Core) => core.knowledgeTimeline(false);
const askAll = (core: Core) => core.knowledgeTimeline(true);

export function Timeline() {
  const [all, setAll] = useState(false);
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={all} onChange={(event) => setAll(event.target.checked)} />
        Show every date, also dates of birth
      </label>
      <Events key={String(all)} all={all} />
    </>
  );
}

function Events({ all }: { all: boolean }) {
  const { answer, problem, change, core } = useAsked(all ? askAll : askDated);
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Reading your documents’ text…</p>;
  if (answer.events.length === 0 && answer.open.length === 0) return <p>No dates found.</p>;
  return (
    <>
      {answer.cut && <p className="small muted">Not all are listed.</p>}
      {answer.open.length > 0 && (
        <Panel title="Unclear dates">
          {answer.open.map((date) => (
            <div key={`${date.evidence.file.id} ${date.key}`} className="knowledge-event">
              <Source file={date.evidence.file} line={date.evidence.line} />
              <div className="buttons">
                {date.readings
                  .filter((reading) => !reading.startsWith("--"))
                  .map((reading) => (
                    <Button key={reading} small onClick={() => void change(() => core.correctDate(date.evidence.file.id, date.key, reading.length === 7 ? `${reading}-01` : reading, false))}>
                      {`It is ${dayText(reading)}`}
                    </Button>
                  ))}
                <Button small onClick={() => void change(() => core.correctDate(date.evidence.file.id, date.key, null, false))}>
                  Not a date
                </Button>
              </div>
            </div>
          ))}
        </Panel>
      )}
      <Panel title="Timeline">
        {answer.events.map((event) => (
          <div key={`${event.evidence.file.id} ${event.key}`} className="knowledge-event">
            <strong>{dayText(event.day)}</strong>
            <span className="muted">{` ${event.meaning ?? ""}${event.corrected ? ", corrected by you" : ""}`}</span>
            <Source file={event.evidence.file} line={event.evidence.line} />
            <Correct
              name={dayText(event.day)}
              corrected={event.corrected}
              onSet={(day) => void change(() => core.correctDate(event.evidence.file.id, event.key, day, false))}
              onClear={() => void change(() => core.correctDate(event.evidence.file.id, event.key, null, true))}
            />
          </div>
        ))}
      </Panel>
    </>
  );
}

type CorrectProps = { name: string; corrected: boolean; onSet(day: string | null): void; onClear(): void };

function Correct({ name, corrected, onSet, onClear }: CorrectProps) {
  const [day, setDay] = useState("");
  return (
    <details>
      <summary className="small">Wrong date?</summary>
      <div className="buttons">
        <input type="date" aria-label={`Right date instead of ${name}`} value={day} onChange={(event) => setDay(event.target.value)} />
        <Button small disabled={!day} onClick={() => onSet(day)}>
          Save
        </Button>
        <Button small onClick={() => onSet(null)}>
          Not a date
        </Button>
        {corrected && (
          <Button small onClick={onClear}>
            Undo my correction
          </Button>
        )}
      </div>
    </details>
  );
}

const askDeadlines = (core: Core): Promise<Deadlines> => core.knowledgeDeadlines();

const BEFORE = [1, 7, 30] as const;

export function Reminders() {
  const { answer, problem, change, core } = useAsked(askDeadlines);
  if (problem) return <p className="problem">{problem}</p>;
  if (!answer) return <p className="muted">Reading your documents’ text…</p>;
  return (
    <>
      <p className="muted small">
        There are no reminders until you make one. They are shown here while Nearfold is open; nothing runs in the background. Check the line: what a date means is a guess.
      </p>
      {answer.due.length > 0 && (
        <Panel title="Due now">
          {answer.due.map((notice) => (
            <div key={`${notice.file.id} ${notice.key}`} className="knowledge-event">
              <strong>{dayText(notice.day)}</strong>
              <span>{notice.daysLeft < 0 ? " has passed" : notice.daysLeft === 0 ? " is today" : ` in ${notice.daysLeft} days`}</span>
              {notice.line === null && <p className="small">The line it was made for is no longer in the file.</p>}
              {notice.corrected && <p className="small">The date was corrected after the reminder was made.</p>}
              <Source file={notice.file} line={notice.line} />
              <Button small onClick={() => void change(() => core.setReminder(notice.file.id, notice.key, null))}>
                Remove reminder
              </Button>
            </div>
          ))}
        </Panel>
      )}
      <Panel title="Coming deadlines">
        {answer.upcoming.length === 0 && <p>None found.</p>}
        {answer.upcoming.map((one) => (
          <div key={`${one.evidence.file.id} ${one.key}`} className="knowledge-event">
            <strong>{one.day ? dayText(one.day) : "Unclear date"}</strong>
            <span className="muted">{` ${one.meaning ?? ""}`}</span>
            <Source file={one.evidence.file} line={one.evidence.line} />
            {one.day ? (
              <label className="small">
                Remind me{" "}
                <select
                  value={one.daysBefore ?? ""}
                  onChange={(event) => {
                    const days = event.target.value === "" ? null : Number(event.target.value);
                    void change(() => core.setReminder(one.evidence.file.id, one.key, days));
                  }}
                >
                  <option value="">no</option>
                  {BEFORE.map((days) => (
                    <option key={days} value={days}>{`${days} ${days === 1 ? "day" : "days"} before`}</option>
                  ))}
                </select>
              </label>
            ) : (
              <p className="small muted">Choose the date on the Timeline to set a reminder.</p>
            )}
          </div>
        ))}
      </Panel>
    </>
  );
}
