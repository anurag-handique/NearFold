import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import type { Core } from "../bridge/core";
import "../shared/tokens.css";
import "../shared/controls.css";
import "./app.css";
import "../features/documents/documents.css";
import { App } from "./App";
import { quietBrowser } from "./browser";
import { Store } from "./store";

export function start(core: Core): void {
  const root = document.getElementById("root");
  if (!root) throw new Error("The page has no #root element");
  quietBrowser();
  createRoot(root).render(
    <StrictMode>
      <App store={new Store(core)} />
    </StrictMode>,
  );
}
