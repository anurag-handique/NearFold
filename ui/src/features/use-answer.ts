import { useEffect, useState } from "react";
import { useApp, useAppState } from "../app/context";
import { isOpen } from "../app/store";
import type { Core } from "../bridge/core";

/** The file counts are read again every few seconds while a job runs. Adding everything up each time would slow it. */
const CHANGES_WHILE_BUSY = 2;

/**
 * Asks the core again whenever the files in the index, tags or collections may have changed. The older answer stays until the
 * new one is there. `ask` must not change from one render to the next. `calm` waits for the end of the running jobs.
 */
export function useAnswer<T>(ask: (core: Core) => Promise<T>, calm = false) {
  const { store } = useApp();
  const { revision, library, jobs } = useAppState();
  const change = jobs.some(isOpen) ? (calm ? "busy" : `busy ${Math.floor(revision / CHANGES_WHILE_BUSY)}`) : revision;
  const [answer, setAnswer] = useState<T | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [tries, setTries] = useState(0);
  useEffect(() => {
    let current = true;
    ask(store.core).then(
      (found) => {
        if (!current) return;
        setAnswer(found);
        setProblem(null);
      },
      (error: unknown) => current && setProblem(store.explain(error).message),
    );
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- these run it again on purpose
  }, [store, ask, change, library, tries]);
  return { answer, problem, retry: () => setTries(tries + 1) };
}
