import type { FileRow, Question } from "../../bridge/types";

/** A question as it is shown. The person may have ended it before there was an answer. */
export type Turn = Question & { stopped?: boolean };
export type Talk = { id: number; turns: readonly Turn[] };

/** Kept in memory alone, so that it is gone when Neofile closes. */
type History = { talks: readonly Talk[]; open: number };
const kept = new WeakMap<object, History>();

export function historyOf(app: object): History {
  return kept.get(app) ?? { talks: [], open: 0 };
}

/** The conversations with this one as it is now. The newest comes first, and an empty one is not listed. */
export function withTalk(talks: readonly Talk[], open: number, turns: readonly Turn[]): readonly Talk[] {
  if (turns.length === 0) return talks;
  const now = { id: open, turns };
  return talks.some(({ id }) => id === open) ? talks.map((talk) => (talk.id === open ? now : talk)) : [now, ...talks];
}

export function forget(app: object, id: number): void {
  const { talks, open } = historyOf(app);
  kept.set(app, { talks: talks.filter((talk) => talk.id !== id), open });
}

export function keep(app: object, open: number, turns: readonly Turn[]): void {
  kept.set(app, { talks: withTalk(historyOf(app).talks, open, turns), open });
}

/** What the Ask screen showed, to show it again after a visit to another screen. */
type Page = { mode: "ask" | "request" | "summary"; mine: string; work: number | null; /** The file that the person chose to work with. */ file: FileRow | null };
const pages = new WeakMap<object, Page>();

export function pageOf(app: object): Page {
  return pages.get(app) ?? { mode: "ask", mine: "", work: null, file: null };
}

export function keepPage(app: object, changed: Partial<Page>): void {
  pages.set(app, { ...pageOf(app), ...changed });
}
