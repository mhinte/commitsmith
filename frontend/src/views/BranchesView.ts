// Branches: list on the left (local group first, remote group below) with the
// wizard entry; the right panel shows the facts of the selected branch. Clicking
// a row only selects it — checking out is an explicit button in the details.

import { arrowsMoveRows, h } from "../dom";
import type { BranchDto, Snapshot } from "../api";
import { panel } from "../components/panel";
import { stashPushEnabled } from "../features/git/helpers";
import { bisectActive, bisectLockHint } from "../features/git/bisect";
import { integrationEnabled, operationLabel, previewFocusKey } from "../features/git/operation";
import { entryLabel, syncBadge } from "../format";
import {
  act,
  askRemotePush,
  askStashDrop,
  openBranchPreview,
  openBranchWizard,
  pushStash,
  remoteFetch,
  remotePull,
  requestRender,
  setStashMessage,
  setStashUntracked,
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
  const current =
    snapshot.repo?.branch ?? snapshot.branches.find((branch) => branch.head)?.name ?? "HEAD";
  const operation = snapshot.operation ?? null;
  const bisecting = bisectActive(snapshot);
  const integrate = integrationEnabled(operation, snapshot.conflict, state.busy > 0) && !bisecting;
  const integrateHint = bisecting
    ? "Bisect aktiv — erst beenden"
    : operation
      ? `${operationLabel(operation)} — erst fortsetzen oder abbrechen`
      : snapshot.conflict
        ? "Konflikt aktiv — erst auflösen"
        : null;
  // The head branch is never a merge/rebase source; remote rows may be B.
  const integration = selected.head
    ? []
    : [
        h("h2", { class: "subhead" }, "Integration"),
        h(
          "div",
          { class: "row branch-actions" },
          h(
            "button",
            {
              "data-focus": previewFocusKey("merge", selected.name),
              disabled: !integrate,
              title: bisectLockHint(
                `${selected.name} in den aktuellen Branch (${current}) mergen — mit Vorschau`,
                bisecting,
              ),
              onclick: () => openBranchPreview("merge", selected.name),
            },
            `Merge in ${current}`,
          ),
          h(
            "button",
            {
              "data-focus": previewFocusKey("rebase", selected.name),
              disabled: !integrate,
              title: bisectLockHint(
                `aktuellen Branch (${current}) auf ${selected.name} rebasen — mit Vorschau`,
                bisecting,
              ),
              onclick: () => openBranchPreview("rebase", selected.name),
            },
            `Rebase auf ${selected.name}`,
          ),
        ),
        integrateHint ? h("div", { class: "hint" }, integrateHint) : null,
      ];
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
          disabled: selected.head || bisecting,
          title: selected.head
            ? "aktueller Branch"
            : bisectLockHint(`zu ${selected.name} wechseln`, bisecting),
          onclick: () => {
            void act({ action: "checkout", name: selected.name });
          },
        },
        selected.head ? "ausgecheckt" : "Wechseln",
      ),
    ),
    ...integration,
  );
}

function stashCard(snapshot: Snapshot): HTMLElement {
  const stashes = snapshot.stashes ?? [];
  const conflict = snapshot.conflict != null;
  const busy = state.busy > 0;
  const bisecting = bisectActive(snapshot);
  const canPush = stashPushEnabled(snapshot.files.length, conflict, busy, bisecting);

  const messageInput = h("input", {
    type: "text",
    name: "stash-message",
    "data-focus": "stash:message",
    "aria-label": "Stash-Nachricht",
    placeholder: "Nachricht (optional) …",
    value: state.stashMessage,
    oninput: (event: Event) => {
      setStashMessage((event.target as HTMLInputElement).value);
    },
  });

  const untracked = h("input", {
    type: "checkbox",
    name: "stash-untracked",
    "data-focus": "stash:untracked",
    checked: state.stashUntracked,
    onchange: (event: Event) => {
      setStashUntracked((event.target as HTMLInputElement).checked);
    },
  });

  const list = h("div", { class: "list stash-list", "aria-label": "Stashes" });
  for (const stash of stashes) {
    list.append(
      h(
        "div",
        { class: "stash-row" },
        h("span", { class: "badge mono" }, `stash@{${stash.index}}`),
        h(
          "span",
          { class: "grow mono stash-message", title: stash.message },
          stash.message || "(ohne Nachricht)",
        ),
        h(
          "button",
          {
            class: "mini",
            "data-focus": `stash:apply:${stash.index}`,
            disabled: conflict || busy || bisecting,
            title: bisectLockHint("Stash anwenden — der Eintrag bleibt", bisecting),
            onclick: () => {
              void act({ action: "stash_apply", index: stash.index });
            },
          },
          "Anwenden",
        ),
        h(
          "button",
          {
            class: "mini",
            "data-focus": `stash:pop:${stash.index}`,
            disabled: conflict || busy || bisecting,
            title: bisectLockHint("Stash anwenden und den Eintrag entfernen", bisecting),
            onclick: () => {
              void act({ action: "stash_pop", index: stash.index });
            },
          },
          "Pop",
        ),
        h(
          "button",
          {
            class: "mini discard-action",
            "data-focus": `stash:drop:${stash.index}`,
            disabled: busy,
            title: "Stash-Eintrag verwerfen",
            onclick: () => askStashDrop(stash),
          },
          "Verwerfen",
        ),
      ),
    );
  }
  if (stashes.length === 0) {
    list.append(h("div", { class: "empty" }, "keine Stashes"));
  }

  const hint = conflict
    ? "Konflikt aktiv — Stash anwenden/pop ist gesperrt"
    : bisecting
      ? "Bisect aktiv — Stash anwenden/pop ist gesperrt"
      : snapshot.files.length === 0
        ? "keine Änderungen zum Stashen"
        : "";

  return panel(
    `Stash (${stashes.length})`,
    h("div", { class: "stash-form" }, messageInput),
    h(
      "div",
      { class: "row stash-controls" },
      h(
        "label",
        { class: "row stash-untracked" },
        untracked,
        h("span", {}, "unversionierte einschließen"),
      ),
      h("span", { class: "grow" }),
      h(
        "button",
        {
          class: "primary",
          "data-focus": "stash:push",
          disabled: !canPush,
          title: bisectLockHint(hint || "Änderungen in den Stash legen", bisecting),
          onclick: pushStash,
        },
        "Stashen",
      ),
    ),
    hint ? h("div", { class: "hint" }, hint) : null,
    list,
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

  const bisecting = bisectActive(snapshot);
  const createRow = h(
    "div",
    { class: "row create-row" },
    h(
      "button",
      {
        class: "primary",
        "data-focus": "branch:wizard",
        disabled: bisecting,
        title: bisectLockHint("Branch aus Typ, Ticket und Beschreibung anlegen", bisecting),
        onclick: openBranchWizard,
      },
      "Neuer Branch…",
    ),
  );

  return h(
    "div",
    { class: "split branches-split" },
    panel("Branches", list, createRow),
    h("div", { class: "branches-side" }, details(snapshot, selected), stashCard(snapshot)),
  );
}
