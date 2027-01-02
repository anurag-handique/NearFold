import { Copy, Minus, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { appWindow } from "../bridge/core";
import { Mark } from "../shared/Mark";
import "./title-bar.css";

/** Where the open app puts its menus, search box and profile. Empty on the pages before it. */
export const TITLE_BAR_SLOT = "title-bar-slot";

/** Whether the app draws the title bar here. It then holds the actions that are on the Overview elsewhere. */
export const hasTitleBar = (): boolean => document.getElementById(TITLE_BAR_SLOT) !== null;

export function TitleBar() {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const read = () => void appWindow.isMaximized().then(setMaximized);
    read();
    addEventListener("resize", read);
    return () => removeEventListener("resize", read);
  }, []);
  return (
    <header className="title-bar" data-tauri-drag-region>
      <Mark />
      <div id={TITLE_BAR_SLOT} className="title-bar-slot" data-tauri-drag-region />
      <div className="title-bar-window">
        <button type="button" aria-label="Minimize window" onClick={appWindow.minimize}>
          <Minus className="icon" aria-hidden />
        </button>
        <button
          type="button"
          aria-label={maximized ? "Restore window" : "Maximize window"}
          onClick={appWindow.toggleMaximize}
        >
          {maximized ? <Copy className="icon title-bar-restore" aria-hidden /> : <Square className="icon" aria-hidden />}
        </button>
        <button type="button" className="title-bar-close" aria-label="Close window" onClick={appWindow.close}>
          <X className="icon" aria-hidden />
        </button>
      </div>
    </header>
  );
}
