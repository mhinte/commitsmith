// The one place that draws: rebuilds #app from the state, restores focus and
// caret, mounts menus and dialogs, and keeps the page inert while a dialog is open.

import { clear, focusedKey, h, caretOf, findByFocusKey, restoreFocus } from "./dom";
import { panel } from "./components/panel";
import { pickerView } from "./features/browser/picker";
import { tokenDialogView } from "./features/token/tokenDialog";
import { commitPreviewDialog } from "./features/commit/previewDialog";
import { releasePreviewDialog } from "./features/release/previewDialog";
import { removeRepoDialog } from "./features/settings/removeDialog";
import { remotePushDialog } from "./features/branches/pushConfirmDialog";
import { branchWizardDialog } from "./features/branches/wizardDialog";
import { discardDialog } from "./features/files/discardDialog";
import { tagConfirmDialog } from "./features/tags/confirmDialog";
import { amendDialog } from "./features/git/amendDialog";
import { stashDropDialog } from "./features/git/stashDropDialog";
import { cherryPickDialog } from "./features/git/cherryPickDialog";
import { undoDialog } from "./features/git/undoDialog";
import { resetDialog } from "./features/git/resetDialog";
import { conflictBanner } from "./features/git/conflictBanner";
import { operationBanner } from "./features/git/operationBanner";
import { mergePreviewDialog } from "./features/git/mergePreviewDialog";
import { conflictDialog } from "./features/git/conflictDialog";
import { conflictAbortDialog } from "./features/git/conflictAbortDialog";
import { bisectBanner } from "./features/git/bisectBanner";
import { bisectResetDialog } from "./features/git/bisectResetDialog";
import { bisectStartDialog } from "./features/git/bisectStartDialog";
import { bisectBannerVisible } from "./features/git/bisect";
import { conflictFileKey } from "./features/git/paths";
import type { Caret } from "./focus";
import { state } from "./state/store";

let app: HTMLElement;

/**
 * Whether the legacy host has anything to draw right now: dialogs, banners,
 * menus, focus hand-off or the no-repository screen. With a repository open
 * and no dialog/banner, skipping the rebuild keeps React interactions snappy.
 */
export function legacySurfaceVisible(): boolean {
  return (
    state.picker !== null ||
    state.tokenDialog ||
    state.commitPreview ||
    state.releasePreview ||
    state.tagConfirm !== null ||
    state.remotePush !== null ||
    state.removeConfirm !== null ||
    state.discardConfirm !== null ||
    state.branchWizard !== null ||
    state.amendConfirm ||
    state.stashConfirm !== null ||
    state.cherryConfirm !== null ||
    state.undoConfirm ||
    state.resetDialog !== null ||
    state.previewDialog !== null ||
    state.conflictDialog !== null ||
    state.conflictAbort !== null ||
    state.bisectResetConfirm ||
    state.bisectStartConfirm !== null ||
    state.needsToken ||
    state.warning !== null ||
    state.pendingFocus !== null ||
    state.menu !== null ||
    state.busy > 0 ||
    state.snapshot === null ||
    state.snapshot.operation != null ||
    state.snapshot.conflict != null ||
    state.snapshot.bisect != null
  );
}

/** Host for the legacy main area and dialogs inside the React shell. */
export function renderLegacy(host: HTMLElement): void {
  app = host;
  render();
}

/**
 * A menu near the bottom edge opens upwards: after mounting, compare the
 * popup's box with the viewport and flip it with a class when it would hang
 * below. (The popup is positioned against its trigger, so this is a class on
 * the popup, not inline styles — the CSP forbids those.)
 */
function fitOpenMenus(): void {
  for (const popup of app.querySelectorAll<HTMLElement>(".menu.open .menu-popup")) {
    popup.classList.remove("up", "right");
    let rect = popup.getBoundingClientRect();
    if (rect.right > window.innerWidth - 8) {
      popup.classList.add("right");
      rect = popup.getBoundingClientRect();
    }
    if (rect.bottom > window.innerHeight - 8 && rect.top >= rect.height) {
      popup.classList.add("up");
    }
  }
}

/**
 * Gives a freshly mounted dialog the keyboard: the control that had it before
 * when it lives in this dialog (typing survives a render), otherwise the close
 * button. The page behind is inert, so a trigger outside is not a target.
 */
function focusDialogClose(
  closeKey: string,
  focusKey: string | undefined,
  selection: Caret | null,
): void {
  const dialog = app.querySelector<HTMLElement>(".modal");
  if (focusKey && dialog && findByFocusKey(dialog, focusKey)) {
    restoreFocus(app, focusKey, selection);
    return;
  }
  findByFocusKey(app, closeKey)?.focus({ preventScroll: true });
}

/**
 * Gives a freshly mounted conflict modal the keyboard: the focused control
 * when it lives inside the modal (the user tabbed to a button, or the next
 * file's pane after a resolve), otherwise the first choice button, falling
 * back to "Schließen" (binary/too-large files).
 */
function focusConflictDialog(path: string): void {
  const dialog = app.querySelector<HTMLElement>(".modal");
  const inside = dialog?.contains(document.activeElement) ?? false;
  if (!dialog || inside) {
    return;
  }
  const target =
    findByFocusKey(dialog, conflictFileKey(path)) ??
    findByFocusKey(dialog, "conflict:ours") ??
    findByFocusKey(dialog, "conflict:close");
  target?.focus({ preventScroll: true });
}

export function render(): void {
  // Rebuilding the view replaces every input; remember which one had the
  // keyboard and where its caret was, and put both back afterwards.
  const active = document.activeElement;
  const focusKey = focusedKey(active);
  const selection = caretOf(active);
  const dialogOpen =
    state.picker !== null ||
    state.tokenDialog ||
    state.commitPreview ||
    state.releasePreview ||
    state.tagConfirm !== null ||
    state.remotePush !== null ||
    state.removeConfirm !== null ||
    state.discardConfirm !== null ||
    state.branchWizard !== null ||
    state.amendConfirm ||
    state.stashConfirm !== null ||
    state.cherryConfirm !== null ||
    state.undoConfirm ||
    state.resetDialog !== null ||
    state.previewDialog !== null ||
    state.conflictDialog !== null ||
    state.conflictAbort !== null ||
    state.bisectResetConfirm ||
    state.bisectStartConfirm !== null;
  // The document scrolls (the main column is no overflow container); the inner
  // scroll boxes keep their position across the rebuild.
  const pageScroll = window.scrollY;
  // Scroll positions of the marked containers survive the rebuild; without
  // this every toggle in a long diff jumps back to the top.
  const scrolls = new Map<string, number>();
  for (const element of app.querySelectorAll<HTMLElement>("[data-scroll]")) {
    scrolls.set(element.dataset.scroll ?? "", element.scrollTop);
  }
  clear(app);

  const page = h("div", { class: "legacy-page" });
  const main = h("main", { class: "main" });
  if (state.needsToken && !state.tokenDialog) {
    main.append(
      h(
        "div",
        { class: "banner warning", role: "status" },
        "Token fehlt oder ungültig — über ⋯ → Token… setzen.",
      ),
    );
  }
  if (state.warning) {
    // A config warning stays until closed, unlike the toasts.
    main.append(
      h(
        "div",
        { class: "banner warning", role: "status" },
        h("span", { class: "grow" }, state.warning),
        h(
          "button",
          {
            class: "mini",
            "aria-label": "Hinweis schließen",
            title: "Hinweis schließen",
            onclick: () => {
              state.warning = null;
              render();
            },
          },
          "×",
        ),
      ),
    );
  }
  // Bisect owns the top of the page while it runs or its result waits for
  // reset; it is independent of the merge/rebase banner.
  const bisect = state.snapshot?.bisect ?? null;
  if (bisect && bisectBannerVisible(bisect)) {
    main.append(bisectBanner(bisect));
  }
  // A running merge/rebase owns the conflict display; the cherry/stash banner
  // stays hidden until the operation is finished or aborted.
  if (state.snapshot?.operation) {
    main.append(operationBanner(state.snapshot.operation));
  } else if (state.snapshot?.conflict) {
    main.append(conflictBanner(state.snapshot.conflict));
  }
  if (state.view === "settings") {
    // The settings page is rendered by the React view.
  } else if (!state.snapshot) {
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
  } else if (state.view !== "overview" && state.view !== "branches") {
    // Branches are rendered by the React view; only settings/empty states
    // continue here until L0e.
  }
  page.append(main);
  page.classList.toggle("is-busy", state.busy > 0);
  app.setAttribute("aria-busy", state.busy > 0 ? "true" : "false");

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
  } else if (state.commitPreview) {
    app.append(commitPreviewDialog());
    const close = app.querySelector<HTMLElement>('[data-focus="commit-preview:close"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (close && !inside) {
      close.focus({ preventScroll: true });
    }
  } else if (state.releasePreview) {
    app.append(releasePreviewDialog());
    const close = app.querySelector<HTMLElement>('[data-focus="release-preview:close"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (close && !inside) {
      close.focus({ preventScroll: true });
    }
  } else if (state.tagConfirm !== null) {
    app.append(tagConfirmDialog());
    const close = app.querySelector<HTMLElement>('[data-focus="tag-confirm:close"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (close && !inside) {
      close.focus({ preventScroll: true });
    }
  } else if (state.remotePush !== null) {
    app.append(remotePushDialog());
    const close = app.querySelector<HTMLElement>('[data-focus="remote-push:close"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (close && !inside) {
      close.focus({ preventScroll: true });
    }
  } else if (state.removeConfirm !== null) {
    app.append(removeRepoDialog());
    const close = app.querySelector<HTMLElement>('[data-focus="repo-remove:close"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (close && !inside) {
      close.focus({ preventScroll: true });
    }
  } else if (state.discardConfirm !== null) {
    app.append(discardDialog());
    focusDialogClose("discard:close", focusKey, selection);
  } else if (state.branchWizard !== null) {
    app.append(branchWizardDialog());
    focusDialogClose("branch-wizard:close", focusKey, selection);
  } else if (state.amendConfirm) {
    app.append(amendDialog());
    focusDialogClose("amend-confirm:close", focusKey, selection);
  } else if (state.stashConfirm !== null) {
    app.append(stashDropDialog());
    focusDialogClose("stash-drop:close", focusKey, selection);
  } else if (state.cherryConfirm !== null) {
    app.append(cherryPickDialog());
    focusDialogClose("cherry-pick:close", focusKey, selection);
  } else if (state.undoConfirm) {
    app.append(undoDialog());
    focusDialogClose("undo:close", focusKey, selection);
  } else if (state.resetDialog !== null) {
    app.append(resetDialog());
    focusDialogClose("reset:close", focusKey, selection);
  } else if (state.previewDialog !== null) {
    app.append(mergePreviewDialog());
    focusDialogClose("merge-preview:close", focusKey, selection);
  } else if (state.conflictDialog !== null) {
    app.append(conflictDialog());
    // The modal takes the keyboard on its first action button ("Meine
    // übernehmen"); after a resolve to the next file, the new pane has focus.
    focusConflictDialog(state.conflictDialog.path);
  } else if (state.conflictAbort !== null) {
    app.append(conflictAbortDialog());
    // "Abbrechen" is the safe default; the backdrop/Escape also do nothing.
    const cancel = app.querySelector<HTMLElement>('[data-focus="conflict-abort:cancel"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (cancel && !inside) {
      cancel.focus({ preventScroll: true });
    }
  } else if (state.bisectResetConfirm) {
    app.append(bisectResetDialog());
    // "Abbrechen" is the safe default; the backdrop/Escape also do nothing.
    const cancel = app.querySelector<HTMLElement>('[data-focus="bisect-reset:cancel"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (cancel && !inside) {
      cancel.focus({ preventScroll: true });
    }
  } else if (state.bisectStartConfirm !== null) {
    app.append(bisectStartDialog());
    const cancel = app.querySelector<HTMLElement>('[data-focus="bisect-start:cancel"]');
    const inside = app.querySelector(".modal")?.contains(document.activeElement) ?? false;
    if (cancel && !inside) {
      cancel.focus({ preventScroll: true });
    }
  } else if (state.pendingFocus) {
    const target = findByFocusKey(app, state.pendingFocus);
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
  window.scrollTo(0, pageScroll);
  // While a git operation runs the page is inert and one full-screen status
  // block owns the interaction: no input, no focus in the frozen UI. It is
  // appended last so a dialog that is still open cannot sit above it.
  const overlay = app.querySelector<HTMLElement>(".busy-overlay");
  if (state.busy > 0) {
    if (!overlay) {
      const busy = h(
        "div",
        {
          class: "busy-overlay",
          role: "status",
          "aria-live": "polite",
          "aria-busy": "true",
          tabindex: "-1",
        },
        h(
          "div",
          { class: "busy-card" },
          h("span", { class: "busy-spinner", "aria-hidden": "true" }),
          h("strong", {}, state.busyLabel ?? "Arbeite …"),
          h("span", { class: "hint" }, "Bitte kurz warten — Eingaben sind gesperrt."),
        ),
      );
      app.append(busy);
    }
    overlay?.focus({ preventScroll: true });
  } else {
    app.querySelector(".busy-overlay")?.remove();
  }
  // After the dialogs are appended: their scroll boxes exist only now.
  for (const element of app.querySelectorAll<HTMLElement>("[data-scroll]")) {
    const top = scrolls.get(element.dataset.scroll ?? "");
    if (top !== undefined) {
      element.scrollTop = top;
    }
  }
  fitOpenMenus();
}
