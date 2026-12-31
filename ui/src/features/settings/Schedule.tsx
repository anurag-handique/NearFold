import { useCallback, useEffect, useState } from "react";
import { useApp, useAppState, useFormats, useSetting } from "../../app/context";
import type { AutomaticStatus } from "../../bridge/types";
import { Button, Line, Select } from "../../shared/controls";
import { formatDateTime, type Formats } from "../../shared/format";
import { WEEKDAYS } from "../../shared/settings";
import { SettingLine } from "./Settings";

const KINDS = [
  ["off", "Off"],
  ["hours", "Every few hours"],
  ["day", "Every day"],
  ["week", "Every week"],
] as const;
const HOURS = ["1", "2", "3", "4", "6", "8", "12", "24"];
const USUAL: Record<string, string> = { off: "off", hours: "hours:6", day: "day:12:00", week: "week:0:12:00" };
const LOOK_MS = 5000;

const HELD: Record<NonNullable<AutomaticStatus["held"]>, string> = {
  paused: "Paused",
  settling: "It is time. Starts in about two minutes.",
  battery: "It is time. Waits until the PC is plugged in.",
  personActive: "It is time. Waits until you are away.",
  idleUnknown: "It is time, but this PC can’t tell whether you are away.",
  retryLater: "The last one did not finish. Tries again within an hour.",
};

function describe(status: AutomaticStatus, formats: Formats): string {
  if (status.paused) {
    return status.pausedUntilMs === null
      ? "Paused until you resume"
      : `Paused until ${formatDateTime(status.pausedUntilMs, formats)}`;
  }
  if (status.running) return "Running now";
  if (status.held) return HELD[status.held];
  if (status.nextMs !== null) return `Next scan ${formatDateTime(status.nextMs, formats)}`;
  return "Starts once a folder is added";
}

/** Scans of every folder at set times, while Nearfold is open. */
export function Schedule() {
  const { store } = useApp();
  const { roots, jobs } = useAppState();
  const formats = useFormats();
  const { value, supported, set } = useSetting("scan.schedule");
  const [status, setStatus] = useState<AutomaticStatus | null>(null);
  const on = value !== "off";

  const read = useCallback(() => {
    // The line says nothing until the next look if this fails.
    store.core.getAutomaticStatus().then(setStatus, () => setStatus(null));
  }, [store]);
  useEffect(() => {
    if (!on) return undefined;
    read();
    const timer = setInterval(read, LOOK_MS);
    return () => clearInterval(timer);
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- another choice or job changes the answer
  }, [on, read, value, roots.length, jobs.length]);

  if (!supported) return null;
  const [kind = "off", first = "", ...rest] = value.split(":");
  const time = kind === "day" ? [first, ...rest].join(":") : rest.join(":");
  const hours = HOURS.includes(first) || kind !== "hours" ? HOURS : [...HOURS, first];
  const setTime = (next: string) => next && set(kind === "day" ? `day:${next}` : `week:${first}:${next}`);
  const change = (action: () => Promise<unknown>) => void store.attempt(action).then(read);
  return (
    <>
      <Line title="Scan by itself" detail="Every folder, while Nearfold is open. A time that was missed is made up for once.">
        <Select label="How often to scan" value={kind} choices={KINDS} onChange={(next) => set(USUAL[next] ?? "off")} />
        {kind === "hours" && (
          <Select
            label="Hours between scans"
            value={first}
            choices={hours.map((each) => [each, each === "1" ? "1 hour" : `${each} hours`])}
            onChange={(next) => set(`hours:${next}`)}
          />
        )}
        {kind === "week" && (
          <Select
            label="Day of the scan"
            value={first}
            choices={WEEKDAYS.map((name, day) => [String(day), name])}
            onChange={(next) => set(`week:${next}:${time}`)}
          />
        )}
        {(kind === "day" || kind === "week") && (
          <span className="hours">
            <input type="time" aria-label="Time of the scan" value={time} onChange={(event) => setTime(event.target.value)} />
          </span>
        )}
      </Line>
      {on && (
        <>
          <Line title="Next scan" detail={status ? describe(status, formats) : "Reading…"}>
            {status?.paused ? (
              <Button small onClick={() => change(() => store.core.resumeAutomatic())}>
                Resume
              </Button>
            ) : (
              <>
                <Button small onClick={() => change(() => store.core.pauseAutomatic(24 * 60))}>
                  Pause for a day
                </Button>
                <Button small onClick={() => change(() => store.core.pauseAutomatic(null))}>
                  Pause
                </Button>
              </>
            )}
          </Line>
          <SettingLine
            setting="scan.scheduleIdle"
            detail="A scan also stops when you come back, and starts again later"
            control="select"
          />
          <SettingLine setting="scan.scheduleBattery" detail="Otherwise it waits until the PC is plugged in" control="switch" />
        </>
      )}
    </>
  );
}
