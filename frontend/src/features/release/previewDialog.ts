// The release note preview: shows the Markdown that would be written and the
// file it goes to. Nothing is written until "Als Datei schreiben" is clicked;
// the dialog itself is the confirmation (overwrites an existing file).

import { h } from "../../dom";
import { modal } from "../../components/modal";
import { closeReleasePreview, exportReleaseNote, state } from "../../state/store";

export function releasePreviewDialog(): HTMLElement {
  const plan = state.snapshot?.plan ?? null;
  const target = plan?.file_name ?? "Release-Notes.md";
  const targetHint = plan?.exists
    ? `${target} existiert bereits und wird überschrieben.`
    : `${target} existiert noch nicht.`;
  const emptyHint =
    plan && !plan.can_export ? "Nichts Neues in diesem Fenster — der Export würde nichts schreiben." : null;
  return modal({
    id: "release-preview",
    title: "Vorschau der Release-Notes",
    onClose: closeReleasePreview,
    children: [
      h("div", { class: "hint" }, `Ziel: ${targetHint}`),
      plan
        ? h(
            "pre",
            { class: "release-preview-text", "data-scroll": "release-preview" },
            plan.lines.join("\n"),
          )
        : h("div", { class: "empty" }, "keine Release-Notes"),
      emptyHint ? h("div", { class: "hint" }, emptyHint) : null,
      h(
        "div",
        { class: "hint" },
        "Nichts wird geschrieben, bis du auf „Als Datei schreiben“ klickst.",
      ),
      h(
        "div",
        { class: "row" },
        h("span", { class: "grow" }),
        h(
          "button",
          { "data-focus": "release-preview:dismiss", onclick: closeReleasePreview },
          "Schließen",
        ),
        plan && plan.can_export
          ? h(
              "button",
              {
                class: "primary",
                "data-focus": "release-preview:write",
                disabled: state.busy > 0,
                onclick: exportReleaseNote,
              },
              "Als Datei schreiben",
            )
          : null,
      ),
    ],
  });
}
