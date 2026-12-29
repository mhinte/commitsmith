// Start: styles, theme, renderer wiring, the Escape chain for dialog/menu, the
// service worker and the first boot. Everything else lives in modules.

import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/views/commit.css";
import "./styles/views/diff.css";
import "./styles/views/branches.css";
import "./styles/views/history.css";
import "./styles/views/picker.css";
import "./styles/views/settings.css";

import { render } from "./app";
import { closePicker, pickerOpen } from "./features/browser/picker";
import {
  applySystemTheme,
  boot,
  cancelAmendReplace,
  cancelBisectReset,
  cancelBisectStart,
  cancelCherryPick,
  cancelDiscard,
  cancelRemoveRepo,
  cancelRemotePush,
  cancelStashDrop,
  cancelUndo,
  closeBranchPreview,
  closeBranchWizard,
  cancelConflictAbort,
  closeCommitPreview,
  closeConflictDialog,
  closeMenu,
  closeReleasePreview,
  closeResetDialog,
  closeTagConfirm,
  closeTokenDialog,
  setRerender,
  state,
} from "./state/store";
import { applyTheme, applyThemeColor, watchSystemTheme } from "./state/theme";
import { startLive } from "./features/live";

setRerender(render);
applyThemeColor(applyTheme());
watchSystemTheme(applySystemTheme);

document.addEventListener(
  "keydown",
  (event) => {
    // The overlay owns the interaction while a git operation runs; without
    // this guard a keyboard shortcut could still reach the frozen page.
    if (state.busy > 0) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  },
  true,
);

document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") {
    return;
  }
  if (pickerOpen()) {
    event.preventDefault();
    closePicker();
  } else if (state.tokenDialog) {
    event.preventDefault();
    closeTokenDialog();
  } else if (state.commitPreview) {
    event.preventDefault();
    closeCommitPreview();
  } else if (state.releasePreview) {
    event.preventDefault();
    closeReleasePreview();
  } else if (state.tagConfirm !== null) {
    event.preventDefault();
    closeTagConfirm();
  } else if (state.remotePush !== null) {
    event.preventDefault();
    cancelRemotePush();
  } else if (state.removeConfirm !== null) {
    event.preventDefault();
    cancelRemoveRepo();
  } else if (state.discardConfirm !== null) {
    event.preventDefault();
    cancelDiscard();
  } else if (state.branchWizard !== null) {
    event.preventDefault();
    closeBranchWizard();
  } else if (state.amendConfirm) {
    event.preventDefault();
    cancelAmendReplace();
  } else if (state.stashConfirm !== null) {
    event.preventDefault();
    cancelStashDrop();
  } else if (state.cherryConfirm !== null) {
    event.preventDefault();
    cancelCherryPick();
  } else if (state.undoConfirm) {
    event.preventDefault();
    cancelUndo();
  } else if (state.resetDialog !== null) {
    event.preventDefault();
    closeResetDialog();
  } else if (state.previewDialog !== null) {
    event.preventDefault();
    closeBranchPreview();
  } else if (state.conflictDialog !== null) {
    event.preventDefault();
    closeConflictDialog();
  } else if (state.conflictAbort !== null) {
    event.preventDefault();
    cancelConflictAbort();
  } else if (state.bisectResetConfirm) {
    event.preventDefault();
    cancelBisectReset();
  } else if (state.bisectStartConfirm !== null) {
    event.preventDefault();
    cancelBisectStart();
  } else if (state.menu) {
    event.preventDefault();
    closeMenu();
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
startLive();
