import { useEffect, useRef } from "react";
import { take, taken } from "./browser";
import { pressed } from "./shortcuts";

/** Calls what `find` returns for the keys pressed, such as "ctrl+shift+p". Undefined leaves the key alone. */
export function useShortcuts(find: (keys: string) => (() => void) | undefined): void {
  const latest = useRef(find);
  useEffect(() => {
    latest.current = find;
  });
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (taken(event) || event.isComposing) return;
      const keys = pressed(event);
      const action = keys === null ? undefined : latest.current(keys);
      if (!action) return;
      take(event);
      if (!event.repeat) action();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
