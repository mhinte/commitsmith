// Branches: list on the left (local group first, remote group below) with the
// create row; the right panel shows the facts of the selected branch. Clicking
// a row only selects it — checking out is an explicit button in the details.

import { arrowsMoveRows, h } from "../dom";
import type { BranchDto, Snapshot } from "../api";
import { panel } from "../components/panel";
import { entryLabel, syncBadge } from "../format";
import {
  act,
  askRemotePush,
  remoteFetch,
  remotePull,
  requestRender,
  state,
} from "../state/store";

function branchRow(branch: BranchDto, selected: boolean): HTMLElement {
  const sync = syncBadge(branch);
  return h(
    "button",
    {
      class: `list-row${selected ? " selected" : ""}`,
      role: "option",
      "aria-selected": selected ? "true" : "false",
      "data-list-row": true,
      "data-focus": `branch:${branch.name}`,
      title: branch.head ? "aktueller Branch" : `${branch.name} auswählen`,
      onclick: () => {
        state.selectedBranch = branch.name;
        requestRender();
      },
    },
    h("span", { class: branch.head ? "badge accent" : "badge" }, branch.head ? "●" : " "),
    h("span", { class: "grow" }, branch.name),
    branch.remote ? h("span", { class: "badge" }, "remote") : null,
    sync ? h("span", { class: "badge" }, sync) : null,
  );
}

function details(snapshot: Snapshot, selected: BranchDto | null): HTMLElement {
  if (!selected) {
    return panel("Details", h("div", { class: "empty" }, "keinen Branch ausgewählt"));
  }
  const fact = (label: string, value: string) =>
    h("div", { class: "fact" }, h("span", { class: "fact-label" }, label), h("span", { class: "fact-value" }, value));

  const recent =
    selected.head && snapshot.history.entries.length > 0
      ? [
          h("h2", { class: "subhead" }, "Letzte Commits"),
          h(
            "div",
            { class: "list" },
            ...snapshot.history.entries.slice(0, 5).map((entry) =>
              h("div", { class: "fact-value mono" }, entryLabel(entry)),
            ),
          ),
        ]
      : [];

  const sync = syncBadge(selected);
  const verify = state.remoteBusy || state.remotePush !== null;
  const branchAction = selected.head && !verify;
  const remoteTitle = (action: string) =>
    selected.head
      ? `aktuellen Branch ${action}`
      : `${action} wirkt nur auf den ausgecheckten Branch`;
  const remote = [
    h("h2", { class: "subhead" }, "Remote"),
    h(
      "div",
      { class: "hint" },
      selected.upstream
        ? `Upstream: ${selected.upstream}${sync ? ` · ${sync}` : ""}`
        : "kein Upstream — Push legt origin als Upstream an",
    ),
    h(
      "div",
      { class: "row branch-actions" },
      h(
        "button",
        {
          "data-focus": "branch:fetch",
          disabled: verify,
          title: "Remote-Stände holen und Verweise aufräumen (git fetch --prune)",
          onclick: () => {
            void remoteFetch();
          },
        },
        "Fetch",
      ),
      h(
        "button",
        {
          "data-focus": "branch:pull",
          disabled: !branchAction,
          title: selected.head
            ? "aktuellen Branch fast-forwarden (git pull --ff-only)"
            : remoteTitle("Pull"),
          onclick: () => {
            void remotePull();
          },
        },
        "Pull",
      ),
      h(
        "button",
        {
          "data-focus": "branch:push",
          disabled: !branchAction,
          title: selected.head
            ? `aktuellen Branch pushen (${selected.upstream ?? "origin"}, kein Force)`
            : remoteTitle("Push"),
          onclick: askRemotePush,
        },
        "Push",
      ),
      state.remoteBusy ? h("span", { class: "hint", role: "status" }, "läuft …") : null,
    ),
  ];
  return panel(
    `Details · ${selected.name}`,
    fact("Kopf", selected.head ? "ja" : "nein"),
    fact("Remote", selected.remote ? "ja" : "nein"),
    fact("Upstream", selected.upstream ?? "—"),
    fact("Sync", sync ?? "—"),
    ...remote,
    ...recent,
    h(
      "div",
      { class: "row branch-actions" },
      h(
        "button",
        {
          class: selected.head ? "" : "primary",
          "data-focus": `branch:checkout:${selected.name}`,
          disabled: selected.head,
          title: selected.head ? "aktueller Branch" : `zu ${selected.name} wechseln`,
          onclick: () => {
            void act({ action: "checkout", name: selected.name });
          },
        },
        selected.head ? "ausgecheckt" : "Wechseln",
      ),
    ),
  );
}

export function branchesView(snapshot: Snapshot): HTMLElement {
  const head = snapshot.branches.find((branch) => branch.head) ?? null;
  const selected =
    snapshot.branches.find((branch) => branch.name === state.selectedBranch) ??
    head ??
    snapshot.branches[0] ??
    null;

  const local = snapshot.branches.filter((branch) => !branch.remote);
  const remote = snapshot.branches.filter((branch) => branch.remote);
  const list = h("div", {
    class: "list branch-list",
    role: "listbox",
    "aria-label": "Branches",
    onkeydown: arrowsMoveRows,
  });
  for (const branch of local) {
    list.append(branchRow(branch, selected?.name === branch.name));
  }
  if (remote.length > 0) {
    list.append(h("h2", { class: "subhead group-head" }, "remote"));
    for (const branch of remote) {
      list.append(branchRow(branch, selected?.name === branch.name));
    }
  }
  if (snapshot.branches.length === 0) {
    list.append(h("div", { class: "empty" }, "keine Branches"));
  }

  const createInput = h("input", {
    type: "text",
    "data-focus": "create-branch",
    placeholder: "neuer Branch, z. B. feat/TICKET-1/add-a-thing",
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === "Enter") {
        event.preventDefault();
        create();
      }
    },
  });
  const create = () => {
    const name = createInput.value.trim();
    if (name) {
      void act({ action: "create_branch", name });
    }
  };
  const createRow = h(
    "div",
    { class: "row create-row" },
    createInput,
    h("button", { "data-focus": "branch:create", onclick: create }, "Anlegen"),
  );

  return h(
    "div",
    { class: "split branches-split" },
    panel("Branches", list, createRow),
    details(snapshot, selected),
  );
}
