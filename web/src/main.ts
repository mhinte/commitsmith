// Start: styles, theme, renderer wiring, the Escape key for the dialog, the
// service worker and the first boot. Everything else lives in modules.

import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/views/picker.css";

import { render } from "./app";
import { closePicker, pickerOpen } from "./features/browser/picker";
import { boot, setRerender } from "./state/store";
import { applyTheme } from "./state/theme";

setRerender(render);
applyTheme();

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && pickerOpen()) {
    event.preventDefault();
    closePicker();
  }
});

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {
      // The app works without the shell cache; localhost is a secure context.
    });
  });
}

void boot();
