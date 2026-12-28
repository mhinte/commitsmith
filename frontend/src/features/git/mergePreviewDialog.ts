// Preview modal for merge/rebase: commits, fast-forward, conflicts (red),
// hooks hint and the execute button, disabled while conflicts remain.

import { modal } from "../../components/modal";
import { h } from "../../dom";
import { closeBranchPreview, executeBranchPreview, state } from "../../state/store";
import {
  commitCountLabel,
  conflictCountLabel,
  previewExecuteEnabled,
  previewFastForwardLabel,
  previewKindLabel,
  previewTitle,
} from "./operation";

export function mergePreviewDialog(): HTMLElement {
  const pending = state.previewDialog;
  const kind = pending?.kind ?? "merge";
  const source = pending?.source ?? "";
  const preview = state.preview;
  const busy = state.busy > 0;
  const executeEnabled = previewExecuteEnabled(preview, busy);

  const body: (Node | string | null)[] = [];
  if (state.previewError) {
    body.push(h("div", { class: "banner error", role: "alert" }, state.previewError));
  }
  if (preview) {
    body.push(
      h(
        "div",
        { class: "row preview-facts" },
        h("span", { class: "badge" }, previewKindLabel(preview.kind)),
        h("span", { class: "fact-value mono" }, preview.source),
        h("span", { class: "badge" }, commitCountLabel(preview.commits.length)),
        h("span", { class: "badge" }, previewFastForwardLabel(preview.fast_forward)),
      ),
      h("h2", { class: "subhead" }, `Commits (${preview.commits.length})`),
      preview.commits.length > 0
        ? h(
            "div",
            { class: "list preview-commits", role: "list", "aria-label": "Commits der Vorschau" },
            ...preview.commits.map((commit) =>
              h(
                "div",
                { class: "preview-commit", role: "listitem", title: commit.id },
                h("span", { class: "badge mono" }, commit.short_id),
                h("span", { class: "grow preview-commit-summary" }, commit.summary),
              ),
            ),
          )
        : h("div", { class: "empty" }, "keine neuen Commits"),
      preview.conflicts.length > 0
        ? h(
            "div",
            { class: "preview-conflicts", role: "group", "aria-label": "Konfliktdateien" },
            h("h2", { class: "subhead" }, conflictCountLabel(preview.conflicts.length)),
            h(
              "ul",
              { class: "preview-conflict-list mono" },
              ...preview.conflicts.map((path) => h("li", {}, path)),
            ),
          )
        : h("div", { class: "hint" }, "keine Konflikte"),
      !preview.can_execute && preview.conflicts.length === 0
        ? h("div", { class: "hint" }, "Ausführen ist für diese Vorschau nicht möglich.")
        : null,
    );
  }
  body.push(
    h(
      "div",
      { class: "hint" },
      "Die Vorschau läuft in einem temporären Worktree und führt dabei Repo-Hooks aus.",
    ),
  );

  const statusText = !preview
    ? state.previewError
      ? ""
      : "Vorschau läuft …"
    : busy
      ? "läuft …"
      : preview.conflicts.length > 0
        ? "Konflikte verhindern das Ausführen."
        : "";
  const executeTitle =
    preview === null
      ? "Vorschau lädt noch"
      : preview.conflicts.length > 0
        ? "Konflikte zuerst lösen — die Vorschau ist nicht sauber"
        : !preview.can_execute
          ? "Ausführen ist für diese Vorschau nicht möglich"
          : kind === "rebase"
            ? `aktuellen Branch auf ${source} rebasen`
            : `${source} in den aktuellen Branch mergen`;

  return modal({
    id: "merge-preview",
    title: previewTitle(kind, source),
    onClose: closeBranchPreview,
    children: [
      ...body,
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow hint", role: "status", "aria-live": "polite" }, statusText),
        h(
          "button",
          { "data-focus": "merge-preview:cancel", onclick: closeBranchPreview },
          "Abbrechen",
        ),
        h(
          "button",
          {
            class: "primary",
            "data-focus": "merge-preview:execute",
            disabled: !executeEnabled,
            title: executeTitle,
            onclick: executeBranchPreview,
          },
          "Ausführen",
        ),
      ),
    ],
  });
}
