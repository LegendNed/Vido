import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { initAppearance } from "./lib/theme";
// Every stylesheet, in cascade order (later ones win at equal specificity).
import "./styles/index.css";
import "./styles/global.css";
import "./features/clips/clips.css";
import "./features/settings/firstRun.css";
import "./styles/motion.css";
import "./features/editor/editor.css";
import "./features/capture/region.css";
import "./features/overlay/overlay.css";
import "./features/overview/overview.css";
import "./features/editor/editorModal.css";
import "./features/capture/qualityCards.css";
import "./features/storage/storage.css";
import "./features/audio/audio.css";
import "./features/clips/viewer.css";
import "./features/clips/clipsHero.css";
import "./features/editor/saveEdit.css";
import "./components/confirmDialog.css";
import "./features/clips/clipGrid.css";
import "./features/export/encodeOptions.css";
import "./features/settings/settings.css";

// Lets CSS style per-window (e.g. transparent HUD / region overlay).
document.documentElement.classList.add(`win-${getCurrentWindow().label}`);
// Mica backdrop + Windows accent color (light/dark follows the system via CSS).
initAppearance();

// The webview's own context menu (reload, inspect) is not useful in an app.
if (!import.meta.env.DEV) {
  window.addEventListener("contextmenu", (e) => {
    e.preventDefault();
  });
}

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
