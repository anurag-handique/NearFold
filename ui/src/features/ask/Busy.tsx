import { useEffect, useState } from "react";
import { useApp } from "../../app/context";
import { useAssistant } from "./use-work";

const POLL_MS = 1000;

/** In the status bar: that an answer is still being made, whatever screen is open. Pressing it goes to it. */
export function Busy() {
  const { store, go } = useApp();
  const { helps } = useAssistant();
  const [doing, setDoing] = useState<string | null>(null);
  useEffect(() => {
    if (!helps) return undefined;
    let current = true;
    const timer = setInterval(() => {
      Promise.all([store.core.getQuestion(), store.core.getAiWork()]).then(
        ([question, work]) => {
          if (!current) return;
          const state = question?.state;
          if (state === "searching") setDoing("Searching your files…");
          else if (state === "starting" || state === "answering") setDoing("Writing an answer…");
          else setDoing(work && (work.state === "starting" || work.state === "working") ? "Working on your request…" : null);
        },
        () => undefined,
      );
    }, POLL_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [store, helps]);
  if (!helps || !doing) return null;
  return (
    <button type="button" className="status-look status-asking" onClick={() => go("ask")}>
      <span className="status-ring" aria-hidden />
      {doing}
    </button>
  );
}
