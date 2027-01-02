import { useEffect } from "react";
import { useStoreState } from "./context";
import type { Store } from "./store";

/** Blurs the window while another one is in front, if the person wants that. files.css does the blurring. */
export function useAway(store: Store): void {
  useStoreState(store);
  const on = store.settingValue("privacy.blurAway") === "on";
  useEffect(() => {
    if (!on) return undefined;
    const { dataset } = document.documentElement;
    const leave = () => void (dataset["away"] = "");
    const back = () => void delete dataset["away"];
    window.addEventListener("blur", leave);
    window.addEventListener("focus", back);
    return () => {
      back();
      window.removeEventListener("blur", leave);
      window.removeEventListener("focus", back);
    };
  }, [on]);
}
