// The one place that draws: rebuilds #app from the state, restores focus and
// caret, and mounts the repository dialog as an overlay on top of an inert page.

import { clear, focusedKey, h, caretOf, restoreFocus } from "./dom";
import { pickerView } from "./features/browser/picker";
import { state } from "./state/store";
import { panel } from "./components/panel";
import { header, nav } from "./views/AppShell";
import { branchesView } from "./views/BranchesView";
import { commitView } from "./views/CommitView";
import { historyView } from "./views/HistoryView";

const root = document.querySelector<HTMLElement>("#app");
if (!root) {
  throw new Error("#app is missing");
}
const app = root;

export function render(): void {
  // Rebuilding the view replaces every input; remember which one had the
  // keyboard and where its caret was, and put both back afterwards.
  const active = document.activeElement;
  const focusKey = focusedKey(active);
  const selection = caretOf(active);
  clear(app);
  // While the dialog is open the page behind it is inert: no Tab stops, no clicks.
  const page = h("div", { class: "page" }, header(), nav());
  if (state.error) {
    page.append(h("div", { class: "banner error" }, state.error));
  }
  const main = h("main");
  if (!state.snapshot) {
    const message =
      state.repos !== null && state.repos.length === 0
        ? `${state.reposMessage ?? "no repositories configured"} — wähle eins über „Repo wählen…“.`
        : "Wähle oben ein Repository und drücke Öffnen.";
    main.append(
      panel(
        "Repository",
        h("div", {}, message),
        h(
          "div",
          { class: "hint" },
          "Repos kommen aus repos = [...] in der User-Config, aus --repos / --repo oder über den Dialog „Repo wählen…“.",
        ),
      ),
    );
  } else {
    const snapshot = state.snapshot;
    if (snapshot.message) {
      main.append(panel("Meldung", h("pre", {}, snapshot.message)));
    }
    if (state.view === "commit") {
      main.append(commitView(snapshot));
    } else if (state.view === "branches") {
      main.append(branchesView(snapshot));
    } else {
      main.append(historyView(snapshot));
    }
  }
  page.append(main);
  if (state.picker) {
    page.setAttribute("inert", "");
  }
  app.append(page);
  if (focusKey) {
    restoreFocus(app, focusKey, selection);
  }
  if (state.picker) {
    app.append(pickerView());
    // The dialog takes the keyboard: its path field unless focus already sits
    // on a control inside the modal (after a listing, the old node is gone).
    const field = app.querySelector<HTMLElement>('[data-focus="picker-path"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (field && !inside) {
      field.focus({ preventScroll: true });
    }
  }
}
