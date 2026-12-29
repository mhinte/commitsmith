import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/layout.css";
import "./styles/components.css";
import "./styles/hub.css";
import "./styles/views/commit.css";
import "./styles/views/diff.css";
import "./styles/views/branches.css";
import "./styles/views/history.css";
import "./styles/views/picker.css";
import "./styles/views/settings.css";
import App from "./App";
import { closePicker, pickerOpen } from "./features/browser/picker";
import {
  cancelAmendReplace,
  cancelBisectReset,
  cancelBisectStart,
  cancelCherryPick,
  cancelConflictAbort,
  cancelDiscard,
  cancelRemotePush,
  cancelRemoveRepo,
  cancelStashDrop,
  cancelUndo,
  closeBranchPreview,
  closeBranchWizard,
  closeCommitPreview,
  closeConflictDialog,
  closeMenu,
  closeReleasePreview,
  closeResetDialog,
  closeTagConfirm,
  closeTokenDialog,
  state,
} from "./state/store";

// Keep the same Escape chain as the old imperative entry point: the topmost
// dialog/menu consumes Escape and the page behind a blocking action ignores
// keyboard shortcuts while the busy overlay owns interaction.
document.addEventListener(
  "keydown",
  (event) => {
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

const host = document.querySelector<HTMLElement>("#app");
if (!host) {
  throw new Error("#app is missing");
}

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {
      // The app works without the shell cache; localhost is a secure context.
    });
  });
}

createRoot(host).render(<App />);
