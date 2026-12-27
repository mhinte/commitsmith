// The one place that draws: rebuilds #app from the state, restores focus and
// caret, mounts menus and dialogs, and keeps the page inert while a dialog is open.

import { clear, focusedKey, h, caretOf, restoreFocus } from "./dom";
import { panel } from "./components/panel";
import { pickerView } from "./features/browser/picker";
import { tokenDialogView } from "./features/token/tokenDialog";
import { state } from "./state/store";
import { sidebar, topbar } from "./views/AppShell";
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
  const dialogOpen = state.picker !== null || state.tokenDialog;
  clear(app);

  const page = h("div", { class: "page" });
  page.append(topbar());

  const main = h("main", { class: "main" });
  if (state.error) {
    main.append(h("div", { class: "banner error", role: "alert" }, state.error));
  }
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
  page.append(h("div", { class: "shell" }, sidebar(), main));

  if (dialogOpen) {
    page.setAttribute("inert", "");
  }
  app.append(page);
  if (focusKey && !dialogOpen) {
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
  } else if (state.tokenDialog) {
    app.append(tokenDialogView());
    const field = app.querySelector<HTMLElement>('[data-focus="token"]');
    if (field) {
      field.focus({ preventScroll: true });
    }
  } else if (state.pendingFocus) {
    const target = app.querySelector<HTMLElement>(`[data-focus="${state.pendingFocus}"]`);
    state.pendingFocus = null;
    target?.focus({ preventScroll: true });
  } else if (state.menu) {
    // A freshly opened menu takes the keyboard on its first enabled item.
    const items = [...app.querySelectorAll<HTMLElement>('.menu.open [role="menuitem"]:not(:disabled)')];
    const inside = items.some((item) => item.contains(document.activeElement));
    if (!inside) {
      items[0]?.focus({ preventScroll: true });
    }
  }
}
