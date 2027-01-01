import { useCallback, useEffect, useRef, useState } from "react";
import { useApp, useAppState, useSetting } from "../../app/context";
import type { Said } from "../../bridge/voice";
import { formatCount } from "../../shared/format";
import { useAssistant } from "../ask/use-work";
import { NEW_SEARCH, toQuery } from "../files/query";

/** How the microphone was switched on, and so how it goes off. */
type By = "key" | "button";
export type Talk =
  | { step: "opening" | "listening"; by: By }
  | { step: "working" }
  | { step: "found"; said: Said; text: string }
  | { step: "about"; said: Said; text: string }
  | { step: "problem"; text: string };

/** Voice is offered when it is switched on and has a model for the chosen language. */
export function useCanTalk(): boolean {
  const { voice } = useAppState();
  const on = useSetting("voice.on").value === "on";
  const language = useSetting("voice.language").value;
  return on && Boolean(voice?.models.some((model) => model.here && model.language === language));
}

const isTalkKey = (event: KeyboardEvent) =>
  event.code === "Space" && event.ctrlKey && !event.shiftKey && !event.altKey && !event.metaKey;

/** Hold Ctrl+Space, or press the button and press it again. What was said is treated like typed text. */
export function useTalk(blocked: boolean) {
  const { store, openSearch, openAsk } = useApp();
  const can = useCanTalk();
  const { helps } = useAssistant();
  const reads = useSetting("voice.read").value === "on";
  const [talk, setTalk] = useState<Talk | null>(null);
  /** Counts up with each start and each end, so that an old answer is not taken for a new one. */
  const turn = useRef(0);
  /** The key can be let go before the microphone is open. */
  const letGo = useRef(false);
  const step = useRef<Talk["step"] | null>(null);
  const by = useRef<By>("key");
  const show = useCallback((next: Talk | null) => {
    step.current = next?.step ?? null;
    setTalk(next);
  }, []);

  const use = useCallback(
    async (said: Said, mine: number) => {
      // Needs no model, so it is answered right here.
      if (said.about !== null) {
        show({ step: "about", said, text: said.about });
        if (reads) void store.core.readAloud(said.about.replaceAll("• ", "")).catch(() => undefined);
        return;
      }
      if (helps) {
        show(null);
        openAsk(said.text, true);
        return;
      }
      openSearch({ text: said.words, inside: false });
      const count = await store.core.countFiles(toQuery({ ...NEW_SEARCH, text: said.words }, "relevance"));
      if (turn.current !== mine) return;
      const text = count === 0 ? "No file has these words in its name." : `Found ${formatCount(count, "file")}.`;
      show({ step: "found", said, text });
      if (reads) void store.core.readAloud(text).catch(() => undefined);
    },
    [helps, openAsk, openSearch, reads, show, store],
  );

  const finish = useCallback(async () => {
    if (step.current === "opening") {
      letGo.current = true;
      return;
    }
    if (step.current !== "listening") return;
    const mine = turn.current;
    show({ step: "working" });
    try {
      const said = await store.core.finishListening();
      if (turn.current === mine) await use(said, mine);
    } catch (error) {
      if (turn.current === mine) show({ step: "problem", text: store.explain(error).message });
    }
  }, [show, store, use]);

  const start = useCallback(
    async (from: By) => {
      if (step.current === "opening" || step.current === "listening") return;
      turn.current += 1;
      const mine = turn.current;
      letGo.current = false;
      by.current = from;
      show({ step: "opening", by: from });
      try {
        await store.core.startListening();
        if (turn.current !== mine) return;
        show({ step: "listening", by: from });
        if (letGo.current) await finish();
      } catch (error) {
        if (turn.current === mine) show({ step: "problem", text: store.explain(error).message });
      }
    },
    [finish, show, store],
  );

  const cancel = useCallback(() => {
    if (step.current === null) return;
    turn.current += 1;
    show(null);
    void store.core.stopVoice().catch(() => undefined);
  }, [show, store]);

  useEffect(() => {
    if (!can) return undefined;
    const isOpen = () => step.current === "opening" || step.current === "listening";
    const down = (event: KeyboardEvent) => {
      if (event.key === "Escape" && step.current !== null) {
        event.preventDefault();
        cancel();
      } else if (isTalkKey(event) && !blocked) {
        event.preventDefault();
        if (!event.repeat) void start("key");
      }
    };
    const up = (event: KeyboardEvent) => {
      if ((event.code === "Space" || event.key === "Control") && isOpen() && by.current === "key") void finish();
    };
    // In another window nobody would see that Nearfold listens.
    const away = () => {
      if (isOpen()) cancel();
    };
    // Before the shortcuts of the app, which use Esc too.
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", away);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", away);
    };
  }, [can, blocked, cancel, finish, start]);

  return { can, talk, start, finish, cancel };
}
