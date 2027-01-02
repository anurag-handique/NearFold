import { useCallback, useEffect, useRef, useState } from "react";
import type { AppError, GroupBy, Page, SearchQuery } from "../../bridge/types";
import { useApp, useAppState } from "../../app/context";

/** Long enough to skip letters typed in a burst, too short to notice. */
const TYPING_MS = 60;
const SLOW_MS = 300;
const NEXT_PAGE = 500;

type Row = { id: number };

export type Results<T extends Row> = {
  /** Null until the first answer arrives. */
  rows: readonly T[] | null;
  /** The search these rows answer, which can be older than what is typed. */
  text: string;
  /** How they are grouped, which can be older than the setting too. */
  group: GroupBy;
  more: boolean;
  error: AppError | null;
  /** The index changed behind a long list, which stays as it was until the person asks for a new one. */
  outdated: boolean;
  /** The first answer is taking a while, so placeholder rows are worth showing. */
  slow: boolean;
  loadMore(): void;
  retry(): void;
};

type Answer<T> = { key: string; text: string; group: GroupBy; rows: readonly T[]; next: string | null };

/** Runs the search as the person types. Old rows stay until new ones arrive, and late answers are dropped. */
export function useResults<T extends Row>(
  query: SearchQuery,
  /** Has to be the same function each time. */
  find: (query: SearchQuery) => Promise<Page<T>>,
): Results<T> {
  const { store } = useApp();
  const { revision } = useAppState();
  const [answer, setAnswer] = useState<Answer<T> | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [slow, setSlow] = useState(false);
  const [tries, setTries] = useState(0);
  const [outdated, setOutdated] = useState(false);
  const triesShown = useRef(0);
  /** Every search gets a number; only the newest may change what is shown. */
  const newest = useRef(0);
  const loading = useRef(false);
  const shown = useRef<Answer<T> | null>(null);
  const key = JSON.stringify(query);
  /** Both at once: the table can ask for more rows before an effect here would have run. */
  const show = useCallback((next: Answer<T>) => {
    shown.current = next;
    setAnswer(next);
  }, []);

  useEffect(() => {
    // The index grew behind a list that has been scrolled. Reloading would lose the person's place.
    const before = shown.current;
    if (before?.key === key && before.rows.length > NEXT_PAGE && tries === triesShown.current) {
      setOutdated(true);
      return;
    }
    newest.current += 1;
    loading.current = false;
    const mine = newest.current;
    const current = () => newest.current === mine;
    const slowTimer = setTimeout(() => current() && setSlow(true), SLOW_MS);
    const timer = setTimeout(
      () => {
        const asked = JSON.parse(key) as SearchQuery;
        find(asked)
          .then(
            (page) => {
              if (!current()) return;
              // Only now: if the index changes before the answer is here, the request still stands.
              triesShown.current = tries;
              show({ key, text: asked.text, group: asked.group ?? "none", rows: page.items, next: page.nextCursor });
              setError(null);
              setOutdated(false);
            },
            (problem: unknown) => current() && setError(store.explain(problem)),
          )
          .finally(() => {
            clearTimeout(slowTimer);
            if (current()) setSlow(false);
          });
      },
      before ? TYPING_MS : 0,
    );
    return () => {
      clearTimeout(timer);
      clearTimeout(slowTimer);
      // Whatever is still on its way answers a question nobody is asking any more.
      newest.current += 1;
      loading.current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the answer changes with the index
  }, [store, find, key, revision, tries, show]);

  const loadMore = useCallback(() => {
    const now = shown.current;
    if (!now?.next || loading.current || now.key !== key) return;
    loading.current = true;
    const mine = newest.current;
    const first = JSON.parse(key) as SearchQuery;
    // Who wants fewer at first gets them in steps of that size.
    const asked = { ...first, cursor: now.next, limit: first.limit ?? NEXT_PAGE };
    void store.attempt(async () => {
      try {
        const page = await find(asked);
        if (newest.current !== mine) return;
        // A scan can shift rows between pages, so a row may come back a second time.
        const known = new Set(now.rows.map((row) => row.id));
        const rows = [...now.rows, ...page.items.filter((row) => !known.has(row.id))];
        show({ ...now, rows, next: page.nextCursor });
      } finally {
        if (newest.current === mine) loading.current = false;
      }
    });
    // A new revision drops a page that was on its way. A new function makes the table ask again.
    // oxlint-disable-next-line react/memo-dependencies, react-hooks/exhaustive-deps -- see above
  }, [store, find, key, revision, show]);

  return {
    rows: answer?.rows ?? null,
    text: answer?.text ?? "",
    group: answer?.group ?? "none",
    more: Boolean(answer?.next),
    error,
    outdated,
    slow: slow && answer === null,
    loadMore,
    retry: useCallback(() => setTries((count) => count + 1), []),
  };
}
