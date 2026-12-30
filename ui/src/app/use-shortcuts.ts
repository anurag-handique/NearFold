import { useEffect, useRef } from "react";

/** Calls what `find` returns for the keys pressed, such as "ctrl+shift+p". Undefined leaves the key alone. */
export function useShortcuts(find: (keys: string) => (() => void) | undefined): void {
  const latest = useRef(find);
  useEffect(() => {
    latest.current = find;
  });
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.altKey || event.metaKey || event.isComposing) return;
      const keys = [event.ctrlKey && "ctrl", event.shiftKey && "shift", event.key.toLowerCase()];
      const action = latest.current(keys.filter(Boolean).join("+"));
      if (!action) return;
      event.preventDefault();
      if (!event.repeat) action();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
