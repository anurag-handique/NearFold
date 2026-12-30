import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { followSystemTheme } from "./app/theme";
import "./shared/tokens.css";
import "./app/app.css";

followSystemTheme(document.documentElement, window.matchMedia("(prefers-color-scheme: dark)"));

const root = document.getElementById("root");
if (!root) throw new Error("The page has no #root element");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
