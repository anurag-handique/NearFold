import { useEffect, useState } from "react";
import { useApp, useAppState } from "../../app/context";
import type { Change, Page } from "../../bridge/types";

/** What was moved so far, newest first. Read again whenever a job that moves files starts, stops or ends. */
export function useChanges() {
  const { store } = useApp();
  const { jobs } = useAppState();
  const [page, setPage] = useState<Page<Change> | null>(null);
  const moves = jobs
    .filter((job) => job.kind === "moves")
    .map((job) => `${job.id} ${job.state}`)
    .join();
  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const found = await store.core.listChanges();
      if (current) setPage(found);
    });
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- `moves` runs it again on purpose
  }, [store, moves]);
  const cursor = page?.nextCursor;
  const more = () =>
    store.attempt(async () => {
      if (!cursor) return;
      const older = await store.core.listChanges(cursor);
      setPage((before) => before && { ...older, items: [...before.items, ...older.items] });
    });
  return { changes: page?.items ?? null, more: cursor ? more : null };
}
