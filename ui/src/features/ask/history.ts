import type { FileRow, KeptTalk, Question } from "../../bridge/types";

/** A question as it is shown. The person may have ended it before there was an answer. */
export type Turn = Question & { stopped?: boolean };
export type Talk = { id: number; /** When something was last asked in it. */ at?: number; turns: readonly Turn[] };

/** Kept in memory, so that it is gone when Neofile closes, unless the person chose to keep it for some days. */
type History = { talks: readonly Talk[]; open: number };
const kept = new WeakMap<object, History>();

export function historyOf(app: object): History {
  return kept.get(app) ?? { talks: [], open: 0 };
}

/** The conversations with this one as it is now. The newest comes first, and an empty one is not listed. */
export function withTalk(talks: readonly Talk[], open: number, turns: readonly Turn[]): readonly Talk[] {
  if (turns.length === 0) return talks;
  const before = talks.find(({ id }) => id === open);
  const now = { id: open, at: before?.turns.length === turns.length ? (before.at ?? Date.now()) : Date.now(), turns };
  return talks.some(({ id }) => id === open) ? talks.map((talk) => (talk.id === open ? now : talk)) : [now, ...talks];
}

export function forget(app: object, id: number): void {
  const { talks, open } = historyOf(app);
  kept.set(app, { talks: talks.filter((talk) => talk.id !== id), open });
  savers.get(app)?.();
}

export function keep(app: object, open: number, turns: readonly Turn[]): void {
  kept.set(app, { talks: withTalk(historyOf(app).talks, open, turns), open });
  savers.get(app)?.();
}

const savers = new WeakMap<object, () => void>();
/** An answer grows while it is written, so it is not saved with every word. */
const SAVE_AFTER_MS = 800;

type Keeper = { getTalks(): Promise<readonly KeptTalk[]>; saveTalks(talks: readonly KeptTalk[]): Promise<void> };

/** Brings back the conversations of earlier days and saves each change from now on. Returns what ends that. */
export function keepForDays(app: object, core: Keeper): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const save = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      // The next change tries again. Nothing on the screen is lost.
      void core.saveTalks(historyOf(app).talks.map(({ id, at = Date.now(), turns }) => ({ id, at, turns }))).catch(() => undefined);
    }, SAVE_AFTER_MS);
  };
  let over = false;
  core.getTalks().then(
    (earlier) => {
      if (over) return;
      const { talks, open } = historyOf(app);
      // What was asked before these came in gets new numbers after them.
      const highest = Math.max(0, ...earlier.map(({ id }) => id));
      const isNew = talks.filter(({ id, at }) => !earlier.some((each) => each.id === id && each.at === at));
      const mine = new Map(isNew.map(({ id }, index) => [id, highest + isNew.length - index]));
      // An answer that was cut off when Neofile closed is not waited for.
      const ended = earlier.map((talk) => ({ ...talk, turns: talk.turns.map((turn) => (turn.state === "answered" ? turn : { ...turn, stopped: true })) }));
      kept.set(app, { talks: [...isNew.map((talk) => ({ ...talk, id: mine.get(talk.id) ?? talk.id })), ...ended], open: mine.get(open) ?? highest + 1 });
      savers.set(app, save);
      save();
    },
    () => undefined,
  );
  return () => {
    over = true;
    clearTimeout(timer);
    savers.delete(app);
  };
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
