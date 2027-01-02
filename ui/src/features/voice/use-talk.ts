import { spokenText } from "../../shared/lists";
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

/** The keys to hold, as they are printed. */
export function useTalkKeys(): string {
  const { value, choices } = useSetting("voice.talkKeys");
  return choices.find(([choice]) => choice === value)?.[1] ?? "";
}

/** So long a pause ends a request that was begun with the button. */
const QUIET_MS = 1200;

/** What was heard so far, and how many of its letters stayed the same since the time before. The rest may still change. */
type Heard = { text: string; sure: number };
const NOTHING: Heard = { text: "", sure: 0 };

/** Whole words alone count as the same. */
function compare(before: Heard, text: string): Heard {
  const old = before.text.split(" ");
  const words = text.split(" ");
  const change = words.findIndex((word, at) => word !== old[at]);
  return { text, sure: change < 0 ? text.length : words.slice(0, change).join(" ").length };
}

/** `keys` is a choice of the setting, such as "ctrl+space" or "f8". */
const isTalkKey = (event: KeyboardEvent, keys: string) =>
  event.code.toLowerCase() === keys.split("+").at(-1) &&
  event.ctrlKey === keys.startsWith("ctrl+") &&
  event.shiftKey === keys.includes("shift+") &&
  !event.altKey &&
  !event.metaKey;

/** Hold the keys, or press the button and press it again. What was said is treated like typed text. */
export function useTalk(blocked: boolean) {
  const { store, openSearch, openAsk } = useApp();
  const can = useCanTalk();
  const keys = useSetting("voice.talkKeys").value;
  const { helps } = useAssistant();
  const reads = useSetting("voice.read").value === "on";
  const [talk, setTalk] = useState<Talk | null>(null);
  /** Counts up with each start and each end, so that an old answer is not taken for a new one. */
  const turn = useRef(0);
  /** The key can be let go before the microphone is open. */
  const letGo = useRef(false);
  const step = useRef<Talk["step"] | null>(null);
  const by = useRef<By>("key");
  const [heard, setHeard] = useState(NOTHING);
  const show = useCallback((next: Talk | null) => {
    step.current = next?.step ?? null;
    setTalk(next);
  }, []);

  const use = useCallback(
    async (said: Said, mine: number) => {
      // Needs no model, so it is answered right here.
      if (said.about !== null) {
        show({ step: "about", said, text: said.about });
        if (reads) void store.core.readAloud(spokenText(said.about)).catch(() => undefined);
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
      const near = count === 0 ? await store.core.closeNames(toQuery({ ...NEW_SEARCH, text: said.words }, "relevance")) : [];
      if (turn.current !== mine) return;
      const text = near[0] ? `Did you mean ${near[0].name}?` : count === 0 ? "No file has these words in its name." : `Found ${formatCount(count, "file")}.`;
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
      setHeard(NOTHING);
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

  // While the person speaks, the words so far are asked for again and again, one request at a time.
  const listening = talk?.step === "listening";
  useEffect(() => {
    if (!listening) return undefined;
    let over = false;
    let timer: ReturnType<typeof setTimeout>;
    const again = async () => {
      const text = await store.core.hearSoFar().catch(() => "");
      if (over) return;
      if (text) setHeard((before) => compare(before, text));
      timer = setTimeout(() => void again(), 300);
    };
    timer = setTimeout(() => void again(), 500);
    return () => {
      over = true;
      clearTimeout(timer);
    };
  }, [listening, store]);

  // With the button, the end is heard: words were said, and then it was quiet for a moment.
  const loudest = useRef(0);
  const quietSince = useRef(0);
  const spoke = heard.text !== "";
  useEffect(() => {
    if (!listening) return undefined;
    if (!spoke) loudest.current = 0;
    quietSince.current = 0;
    const timer = setInterval(() => {
      store.core.voiceLevel().then(
        (level) => {
          loudest.current = Math.max(loudest.current, level);
          if (level > Math.max(2, loudest.current / 6)) quietSince.current = 0;
          else if (quietSince.current === 0) quietSince.current = Date.now();
          else if (spoke && by.current === "button" && Date.now() - quietSince.current > QUIET_MS) void finish();
        },
        () => undefined,
      );
    }, 100);
    return () => clearInterval(timer);
  }, [listening, spoke, finish, store]);

  useEffect(() => {
    if (!can) return undefined;
    const isOpen = () => step.current === "opening" || step.current === "listening";
    const down = (event: KeyboardEvent) => {
      if (event.key === "Escape" && step.current !== null) {
        event.preventDefault();
        cancel();
      } else if (isTalkKey(event, keys) && !blocked) {
        event.preventDefault();
        if (!event.repeat) void start("key");
      }
    };
    const up = (event: KeyboardEvent) => {
      const ends = event.code.toLowerCase() === keys.split("+").at(-1) || (event.key === "Control" && keys.startsWith("ctrl+"));
      if (ends && isOpen() && by.current === "key") void finish();
    };
    // In another window nobody would see that Neofile listens.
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
  }, [can, blocked, cancel, finish, keys, start]);

  return { can, talk, heard, start, finish, cancel };
}
