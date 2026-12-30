import { useEffect, useState } from "react";
import { useApp, useAppState } from "../../app/context";
import type { Change } from "../../bridge/types";

/** What was moved so far, newest first. Read again whenever a job that moves files starts, stops or ends. */
export function useChanges(): Change[] | null {
  const { store } = useApp();
  const { jobs } = useAppState();
  const [changes, setChanges] = useState<Change[] | null>(null);
  const moves = jobs
    .filter((job) => job.kind === "moves")
    .map((job) => `${job.id} ${job.state}`)
    .join();
  useEffect(() => {
    let current = true;
    void store.attempt(async () => {
      const found = await store.core.listChanges();
      if (current) setChanges(found);
    });
    return () => {
      current = false;
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- `moves` runs it again on purpose
  }, [store, moves]);
  return changes;
}
