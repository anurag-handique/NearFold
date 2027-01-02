import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { appWindow, type Core } from "../bridge/core";
import "../shared/tokens.css";
import "../shared/themes.css";
import "../shared/controls.css";
import "./app.css";
import "./files.css";
import "./looks.css";
import "../features/documents/documents.css";
import { App } from "./App";
import { quietBrowser } from "./browser";
import { Store } from "./store";
import { TitleBar } from "./TitleBar";

export function start(core: Core): void {
  const root = document.getElementById("root");
  if (!root) throw new Error("The page has no #root element");
  quietBrowser();
  const titleBar = appWindow.drawsTitleBar();
  document.documentElement.toggleAttribute("data-title-bar", titleBar);
  createRoot(root).render(
    <StrictMode>
      {titleBar && <TitleBar />}
      <App store={new Store(core)} />
    </StrictMode>,
  );
}
