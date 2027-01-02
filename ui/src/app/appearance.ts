import { useEffect, useSyncExternalStore } from "react";
import { useSetting } from "./context";

export function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (changed) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", changed);
      return () => media.removeEventListener("change", changed);
    },
    () => window.matchMedia(query).matches,
  );
}

/** The theme in use, after "Match the system" has been worked out. */
export function useTheme(): "light" | "dark" {
  const { value } = useSetting("appearance.theme");
  const dark = useMedia("(prefers-color-scheme: dark)");
  if (value === "light" || value === "dark") return value;
  return dark ? "dark" : "light";
}

export function useTextScale(): number {
  return Number(useSetting("appearance.textSize").value) / 100;
}

/** Below this width the details pane opens over the table. Larger text needs a wider window. */
export function useNarrow(): boolean {
  return useMedia(`(width < ${1100 * useTextScale()}px)`);
}

/** Puts the appearance settings on the page, where tokens.css and app.css read them. */
export function useAppearance(): void {
  const theme = useTheme();
  const accent = useSetting("appearance.accent").value;
  const density = useSetting("appearance.density").value;
  const textSize = useSetting("appearance.textSize").value;
  const reduceMotion = useSetting("appearance.reduceMotion").value;
  useEffect(() => {
    Object.assign(document.documentElement.dataset, { theme, accent, density, textSize, reduceMotion });
  }, [theme, accent, density, textSize, reduceMotion]);
}
