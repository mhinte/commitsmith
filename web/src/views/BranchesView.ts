// Branches, staging and diff (today's shape; slice 16 moves files + diff to
// the commit view).

import { h } from "../dom";
import type { FileDto, Snapshot } from "../api";
import { panel } from "../components/panel";
import { syncBadge } from "../format";
import { act } from "../state/store";

export function branchesView(snapshot: Snapshot): HTMLElement {
  const branches = h(
    "div",
    { class: "list" },
    ...snapshot.branches.map((branch) => {
      const sync = syncBadge(branch);
      return h(
        "button",
        {
          class: "list-row",
          disabled: branch.head,
          title: branch.head ? "aktueller Branch" : `zu ${branch.name} wechseln`,
          onclick: () => {
            void act({ action: "checkout", name: branch.name });
          },
        },
        h("span", { class: branch.head ? "badge accent" : "badge" }, branch.head ? "●" : " "),
        h("span", { class: "grow" }, branch.name),
        branch.remote ? h("span", { class: "badge" }, "remote") : null,
        sync ? h("span", { class: "badge" }, sync) : null,
      );
    }),
  );
  if (snapshot.branches.length === 0) {
    branches.append(h("div", { class: "empty" }, "keine Branches"));
  }

  const createInput = h("input", {
    type: "text",
    "data-focus": "create-branch",
    placeholder: "neuer Branch, z. B. feat/TICKET-1/add-a-thing",
  });
  const createRow = h(
    "div",
    { class: "row" },
    createInput,
    h(
      "button",
      {
        onclick: () => {
          const name = createInput.value.trim();
          if (name) {
            void act({ action: "create_branch", name });
          }
        },
      },
      "Anlegen",
    ),
  );

  const files = h(
    "div",
    { class: "list" },
    ...snapshot.files.map((file: FileDto) => {
      const paths = file.origin ? [file.origin, file.path] : [file.path];
      const label = file.origin ? `${file.origin} → ${file.path}` : file.path;
      const badgeClass = file.staged === "staged" ? "badge staged" : file.staged === "partial" ? "badge partial" : "badge";
      const loadDiff = () => {
        void act({ action: "diff", path: file.path, staged: file.index !== null });
      };
      return h(
        "div",
        { class: "row" },
        h("span", { class: badgeClass }, file.staged),
        h(
          "button",
          { class: "list-row", onclick: loadDiff, title: "Diff laden" },
          h("span", { class: "grow" }, label),
        ),
        file.staged !== "staged"
          ? h(
              "button",
              {
                onclick: () => {
                  void act({ action: "stage", paths });
                },
              },
              "Stage",
            )
          : null,
        file.staged !== "unstaged"
          ? h(
              "button",
              {
                onclick: () => {
                  void act({ action: "unstage", paths });
                },
              },
              "Unstage",
            )
          : null,
      );
    }),
  );
  if (snapshot.files.length === 0) {
    files.append(h("div", { class: "empty" }, "keine Änderungen"));
  }

  const diffPanel = snapshot.diff
    ? panel(
        `Diff · ${snapshot.diff.path} (${snapshot.diff.staged ? "index" : "worktree"})`,
        snapshot.diff.text.trim()
          ? h("pre", {}, snapshot.diff.text)
          : h("div", { class: "empty" }, "kein Unterschied (z. B. neue, noch ungetrackte Datei)"),
      )
    : panel("Diff", h("div", { class: "empty" }, "Datei anklicken, um den Diff zu laden"));

  return h(
    "div",
    {},
    h("div", { class: "split" }, panel("Branches", branches, createRow), panel("Dateien", files)),
    diffPanel,
  );
}
