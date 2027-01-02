import { useEffect, useState } from "react";
import { stillness } from "./stillness";

const TICK_MS = 16;
/** One letter at a time. A long answer takes several, so that it is all there in about four seconds. */
const TICKS = 250;

/** How many letters of a text are there by now. */
export function useTyping(text: string, live: boolean): number {
  const [shown, setShown] = useState(() => (live && !stillness() ? 0 : text.length));
  const done = shown >= text.length;
  useEffect(() => {
    if (done) return undefined;
    const timer = setInterval(() => setShown((now) => now + Math.ceil(text.length / TICKS)), TICK_MS);
    return () => clearInterval(timer);
  }, [done, text]);
  return done ? text.length : shown;
}

/** Text that writes itself. Only text that has passed the check. Of speech, the letters after `sure` may still change and are paler. */
export function Typed({ text, live, sure = text.length }: { text: string; live: boolean; sure?: number }) {
  const written = text.slice(0, useTyping(text, live));
  if (written.length <= sure) return written;
  return (
    <>
      {written.slice(0, sure)}
      <span className="muted">{written.slice(sure)}</span>
    </>
  );
}
