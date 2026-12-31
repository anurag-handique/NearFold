import { useEffect } from "react";
import { useStoreState } from "../../app/context";
import type { Store } from "../../app/store";

const CHECK_MS = 5000;
/** The core counts minutes, so it need not hear of every key. */
const TELL_MS = 20_000;

/** Tells the core that someone is here, and notices when it has locked the vault or the window. */
export function useLockWatch(store: Store) {
  const { vault } = useStoreState(store);
  const needed = vault !== null && (vault.appLock || vault.state === "open");
  useEffect(() => {
    if (!needed) return;
    let told = 0;
    const here = () => {
      if (Date.now() - told < TELL_MS) return;
      told = Date.now();
      store.core.stillHere().catch(() => undefined);
    };
    const events = ["pointerdown", "pointermove", "keydown", "wheel"] as const;
    for (const event of events) addEventListener(event, here, { passive: true });
    const timer = setInterval(() => void store.checkLock(), CHECK_MS);
    return () => {
      for (const event of events) removeEventListener(event, here);
      clearInterval(timer);
    };
  }, [store, needed]);
}
