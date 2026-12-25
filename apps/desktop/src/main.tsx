import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./index.css";
import { tauriApi } from "./ipc/client";
import { tauriWindow } from "./ipc/window";

const root = document.getElementById("root");
if (!root) throw new Error("Missing #root element");
createRoot(root).render(
  <StrictMode>
    <App api={tauriApi} host={tauriWindow} />
  </StrictMode>,
);
