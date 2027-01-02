import { useCallback } from "react";

const SCROLL_KEYS = new Set(["PageUp", "PageDown", "Home", "End", "ArrowUp", "ArrowDown"]);

/**
 * Keeps the newest turn of a talk in sight while its answer grows. A long answer stops with its question at the top, so
 * that it can be read from the beginning. Once the person scrolls, the talk stays where it is until the next turn.
 *
 * `turn` changes with each new turn. Give what is returned to the list of turns as its `ref`. Its parent is what scrolls.
 */
export function useFollow(turn: string): (talk: HTMLElement | null) => (() => void) | undefined {
  return useCallback(
    (talk) => {
      const view = talk?.parentElement;
      if (!talk || !view || !turn) return undefined;
      const follow = () => {
        const last = talk.lastElementChild;
        if (!last) return;
        const top = view.scrollTop + last.getBoundingClientRect().top - view.getBoundingClientRect().top;
        view.scrollTop = Math.min(view.scrollHeight - view.clientHeight, top);
      };
      follow();
      const grows = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(follow);
      grows?.observe(talk);
      for (const child of talk.children) grows?.observe(child);
      const stop = () => grows?.disconnect();
      const key = (event: KeyboardEvent) => {
        if (SCROLL_KEYS.has(event.key) && !(event.target instanceof HTMLTextAreaElement)) stop();
      };
      view.addEventListener("wheel", stop, { passive: true });
      view.addEventListener("touchmove", stop, { passive: true });
      view.addEventListener("keydown", key);
      return () => {
        stop();
        view.removeEventListener("wheel", stop);
        view.removeEventListener("touchmove", stop);
        view.removeEventListener("keydown", key);
      };
    },
    [turn],
  );
}
