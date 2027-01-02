import { useCallback, useEffect, useState } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { AiTask, AiWork } from "../../bridge/types";

const POLL_MS = 400;

/** What the assistant may do: read and answer, and also suggest names and folders. */
export function useAssistant() {
  const { ai, organise } = useAppState();
  const on = useSetting("assistant.on").value === "on";
  const suggest = useSetting("assistant.suggestChanges").value === "ask";
  const helps = on && Boolean(ai?.models.some((model) => model.purpose === "answers" && model.here));
  return { helps, suggests: helps && suggest && organise };
}

/** One piece of work for the model. Leaving the screen stops it, unless it `stays`, as on Ask. */
export function useWork({ stays = false }: { stays?: boolean } = {}) {
  const { store } = useApp();
  const [work, setWork] = useState<AiWork | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const busy = work !== null && (work.state === "starting" || work.state === "working");

  useEffect(
    () => () => {
      if (!stays) void store.core.dropAiWork().catch(() => undefined);
    },
    [store, stays],
  );
  const id = work?.id;
  useEffect(() => {
    if (!busy) return undefined;
    let current = true;
    const timer = setInterval(() => {
      store.core.getAiWork().then(
        // Another screen may have started something else meanwhile.
        (now) => current && setWork(now?.id === id ? now : null),
        (error: unknown) => current && setProblem(store.explain(error).message),
      );
    }, POLL_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [store, busy, id]);

  const start = useCallback(
    async (task: AiTask) => {
      setProblem(null);
      try {
        setWork(await store.core.startAiWork(task));
      } catch (error) {
        setWork(null);
        setProblem(store.explain(error).message);
      }
    },
    [store],
  );
  const drop = () => {
    setWork(null);
    void store.attempt(() => store.core.dropAiWork());
  };
  return { work, problem, busy, start, drop, setWork };
}
