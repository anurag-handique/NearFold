import { useEffect, useSyncExternalStore } from "react";

/** How many the search on screen found, in words, for the bar at the foot of the window. */
let line = "";
const listeners = new Set<() => void>();

function set(next: string) {
  line = next;
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

export const useFoundLine = () => useSyncExternalStore(subscribe, () => line);

/** Says it for as long as the list that found it is on screen. */
export function useSayFound(words: string) {
  useEffect(() => {
    set(words);
    return () => set("");
  }, [words]);
}
