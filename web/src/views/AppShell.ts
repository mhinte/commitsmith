// Header (repo choice, token, refresh) and the three-section navigation.
// Both read the shared state and ask for a redraw after changing it.

import { setToken, tokenValue } from "../api";
import { h } from "../dom";
import { openPicker } from "../features/browser/picker";
import { act, boot, openRepo, requestRender, state, type View } from "../state/store";

export function header(): HTMLElement {
  const repos = state.repos ?? [];
  const select = h("select", {
    "data-focus": "repo",
    onchange: (event: Event) => {
      state.chosenRepo = (event.target as HTMLSelectElement).value;
    },
  });
  for (const repo of repos) {
    const label = repo.error
      ? `${repo.name} — ${repo.error}`
      : `${repo.name}${repo.branch ? ` (${repo.branch})` : ""}${repo.open ? " · offen" : ""}`;
    select.append(
      h("option", { value: repo.path, disabled: repo.error !== null }, label),
    );
  }
  if (repos.length === 0) {
    select.append(h("option", { value: "" }, "keine Repositories"));
  }
  // A repo picked in the dialog need not be on the allowlist; show it anyway.
  // The server compares paths canonically for `open`, so a differently spelled
  // allowlist entry of the same repo is not listed twice.
  const openRepoInfo = state.snapshot?.repo ?? null;
  if (openRepoInfo && !repos.some((repo) => repo.open)) {
    select.append(
      h(
        "option",
        { value: openRepoInfo.path },
        `${openRepoInfo.name} (${openRepoInfo.branch}) · offen`,
      ),
    );
  }
  if (
    state.chosenRepo &&
    (repos.some((repo) => repo.path === state.chosenRepo) ||
      openRepoInfo?.path === state.chosenRepo)
  ) {
    select.value = state.chosenRepo;
  }
  const openButton = h(
    "button",
    {
      class: "primary",
      disabled: !state.chosenRepo,
      onclick: () => {
        if (state.chosenRepo) {
          void openRepo(state.chosenRepo);
        }
      },
    },
    "Öffnen",
  );
  const pickButton = h(
    "button",
    {
      onclick: () => {
        void openPicker();
      },
    },
    "Repo wählen…",
  );
  const refresh = h(
    "button",
    {
      disabled: !state.snapshot,
      onclick: () => {
        void act({ action: "refresh" });
      },
    },
    "Aktualisieren",
  );
  // Optional bearer token: only a server bound beyond loopback asks for it.
  // Saving it reloads the repos and snapshot, so a 401 banner clears at once.
  const tokenInput = h("input", {
    type: "password",
    class: "token",
    "data-focus": "token",
    placeholder: "Token",
    title: "Bearer-Token für den LAN-Betrieb; bleibt in diesem Browser gespeichert",
    value: tokenValue(),
    onchange: (event: Event) => {
      const raw = (event.target as HTMLInputElement).value.trim();
      if (raw && !/^[\x21-\x7e]+$/.test(raw)) {
        state.error = "Token: nur sichtbares ASCII (Buchstaben, Ziffern, - . _ ~ + / =)";
        requestRender();
        return;
      }
      setToken(raw);
      void boot();
    },
  });
  const info = state.snapshot?.repo
    ? `${state.snapshot.repo.name} · ${state.snapshot.repo.branch} · rev ${state.snapshot.revision}`
    : "kein Repo offen";
  return h(
    "header",
    {},
    h("h1", {}, "commitsmith"),
    select,
    openButton,
    pickButton,
    refresh,
    tokenInput,
    h("span", { class: "repo-info" }, info),
  );
}

export function nav(): HTMLElement {
  const views: [View, string][] = [
    ["commit", "Commit"],
    ["branches", "Branches"],
    ["history", "History"],
  ];
  return h(
    "nav",
    {},
    ...views.map(([view, label]) =>
      h(
        "button",
        {
          class: state.view === view ? "active" : "",
          disabled: !state.snapshot,
          onclick: () => {
            state.view = view;
            requestRender();
          },
        },
        label,
      ),
    ),
  );
}
