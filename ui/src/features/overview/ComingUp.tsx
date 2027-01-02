import { CalendarClock, ChevronRight } from "lucide-react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { Core } from "../../bridge/core";
import { Button, Panel } from "../../shared/controls";
import { formatCount } from "../../shared/format";
import { dayText } from "../knowledge/shared";
import { useAnswer } from "../use-answer";
import { Item } from "./Item";

const SHOWN = 5;
/** Days in which a date stands out. */
const SOON = 7;
const DAY = 86_400_000;
export const MEANINGS: Readonly<Record<string, string>> = { due: "Due", ends: "Ends", renews: "Renews" };
const askDeadlines = (core: Core) => core.knowledgeDeadlines();

/** From today here to `day`, such as "2027-01-04". */
export function daysTo(day: string, now = new Date()): number {
  return Math.round((Date.parse(`${day}T00:00:00Z`) - Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())) / DAY);
}

export function inDays(days: number): string {
  // A document can name only the month. Its first day may have passed.
  if (days < 0) return "This month";
  if (days === 0) return "Today";
  if (days === 1) return "Tomorrow";
  if (days < 60) return `In ${days} days`;
  return days < 730 ? `In ${Math.round(days / 30.4)} months` : `In ${formatCount(Math.round(days / 365), "year")}`;
}

/** Dates in the person's documents that something is due, ends or renews on. Only there when documents are read. */
export function ComingUp() {
  const { texts } = useAppState();
  const on = useSetting("search.contents").value === "on";
  return texts && on ? <Dates /> : null;
}

function Dates() {
  const { openReminders } = useApp();
  const { answer, problem } = useAnswer(askDeadlines, true);
  const seen = new Set<string>();
  const dates = (answer?.upcoming ?? []).flatMap(({ evidence: { file, line }, key, day, meaning }) => {
    // A document often says the same date twice.
    const same = `${file.id} ${day} ${meaning}`;
    if (!day || seen.has(same)) return [];
    seen.add(same);
    return [{ id: `${file.id} ${key}`, name: file.name, line, left: daysTo(day), title: `${MEANINGS[meaning ?? ""] ?? "Date"} ${dayText(day)}` }];
  });
  return (
    <Panel
      title="Coming up"
      action={
        <Button look="link" onClick={openReminders}>
          All dates
        </Button>
      }
    >
      {dates.length === 0 ? (
        <p className="panel-text buttons muted">{problem ?? (answer ? "No dates coming up in your documents." : "Looking for dates…")}</p>
      ) : (
        dates.slice(0, SHOWN).map(({ id, name, line, left, title }) => (
          // What a date means is read from its line, which the next screen shows with it.
          <Item key={id} icon={CalendarClock} title={title} detail={name} label={`${title}, ${inDays(left)}, in ${name}`} hint={line} onClick={openReminders}>
            <span className={left <= SOON ? "small item-soon" : "small muted"}>{inDays(left)}</span>
            <ChevronRight className="icon" aria-hidden />
          </Item>
        ))
      )}
    </Panel>
  );
}
