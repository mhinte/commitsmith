// The shell: top bar (repo, branch, theme and overflow menu) and the sidebar
// with the four sections (settings stays reachable without a session). Both
// read the shared state and request a redraw.

import { h } from "../dom";
import { logoMark } from "../assets/mark";
import { menu, type MenuItem } from "../components/menu";
import { openPicker } from "../features/browser/picker";
import { operationBadge } from "../features/git/operation";
import { BISECT_BADGE } from "../features/git/bisect";
import { syncBadge, versionLabel } from "../format";
import {
  act,
  closeMenu,
  openRepo,
  openSettings,
  openTokenDialog,
  requestRender,
  setTheme,
  state,
  toggleMenu,
  type View,
} from "../state/store";

function repoSelect(): HTMLElement {
  const repos = state.repos ?? [];
  const select = h("select", {
    class: "repo-select",
    "data-focus": "repo",
    title: "Repository wechseln",
    onchange: (event: Event) => {
      const path = (event.target as HTMLSelectElement).value;
      if (!path) {
        return;
      }
      state.chosenRepo = path;
      requestRender();
      void openRepo(path);
    },
  });
  for (const repo of repos) {
    const label = repo.error
      ? `${repo.name} — ${repo.error}`
      : `${repo.name}${repo.branch ? ` (${repo.branch})` : ""}${repo.open ? " · offen" : ""}`;
    select.append(h("option", { value: repo.path, disabled: repo.error !== null }, label));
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
  return select;
}

function branchInfo(): HTMLElement {
  const info = state.snapshot?.repo ?? null;
  if (!info) {
    return h("span", { class: "branch-info muted" }, "kein Repo offen");
  }
  const head = state.snapshot?.branches.find((branch) => branch.head) ?? null;
  const sync = head ? syncBadge(head) : null;
  const detached = info.branch.startsWith("detached at ");
  return h(
    "span",
    { class: "branch-info", title: info.path },
    detached ? null : h("span", { class: "branch-dot", "aria-hidden": "true" }, "●"),
    h("span", { class: "branch-name", title: info.branch }, info.branch),
    sync ? h("span", { class: "badge" }, sync) : null,
  );
}

function themeMenu(): HTMLElement {
  const modes: [typeof state.themeMode, string][] = [
    ["system", "System"],
    ["light", "Hell"],
    ["dark", "Dunkel"],
  ];
  const items: MenuItem[] = modes.map(([mode, label]) => ({
    key: mode,
    label,
    checked: state.themeMode === mode,
    onSelect: () => setTheme(mode),
  }));
  const active = modes.find(([mode]) => mode === state.themeMode)?.[1] ?? "System";
  return menu({
    id: "theme",
    label: state.theme === "dark" ? "☾" : "☀",
    title: `Theme: ${active}`,
    items,
    open: state.menu === "theme",
    onToggle: () => toggleMenu("theme"),
    onClose: closeMenu,
  });
}

function overflowMenu(): HTMLElement {
  const items: MenuItem[] = [
    {
      key: "refresh",
      label: "Aktualisieren",
      icon: "⟳",
      disabled: !state.snapshot,
      onSelect: () => {
        closeMenu();
        void act({ action: "refresh" });
      },
    },
  ];
  // The token entry exists only while the server actually asks for one.
  if (state.needsToken) {
    items.push({ key: "token", label: "Token…", icon: "⚿", onSelect: openTokenDialog });
  }
  return menu({
    id: "overflow",
    label: "⋯",
    title: "Mehr",
    items,
    open: state.menu === "overflow",
    onToggle: () => toggleMenu("overflow"),
    onClose: closeMenu,
  });
}

export function topbar(): HTMLElement {
  return h(
    "header",
    { class: "topbar" },
    h(
      "div",
      { class: "brand" },
      logoMark(24, "brand-mark"),
      h("span", { class: "brand-name" }, "commitsmith"),
      state.version
        ? h(
            "span",
            { class: "badge version-badge", title: `Version ${versionLabel(state.version)}` },
            versionLabel(state.version),
          )
        : null,
    ),
    repoSelect(),
    branchInfo(),
    h(
      "span",
      {
        class: `conn ${state.connection}`,
        title:
          state.connection === "live"
            ? "Live-Aktualisierung verbunden"
            : state.connection === "polling"
              ? "Live-Aktualisierung: Polling alle 3 s"
              : "Live-Aktualisierung getrennt",
        "aria-live": "polite",
      },
      state.connection === "live" ? "live" : state.connection === "polling" ? "Polling" : "offline",
    ),
    h("span", { class: "grow" }),
    h(
      "button",
      {
        class: "pick-repo",
        "data-focus": "picker-open",
        onclick: () => {
          void openPicker();
        },
      },
      "Repo wählen…",
    ),
    themeMenu(),
    overflowMenu(),
  );
}

export function sidebar(): HTMLElement {
  const views: [View, string, string][] = [
    ["commit", "Commit", "✎"],
    ["branches", "Branches", "⎇"],
    ["history", "History", "◷"],
    ["settings", "Einstellungen", "⚙"],
  ];
  const stashCount = state.snapshot?.stashes?.length ?? 0;
  const conflict = state.snapshot?.conflict != null;
  const operation = state.snapshot?.operation ?? null;
  const bisect = state.snapshot?.bisect ?? null;
  const tools =
    stashCount > 0 || conflict || operation || bisect
      ? [
          h(
            "div",
            { class: "side-tools", "aria-label": "Git-Werkzeuge" },
            h("div", { class: "side-tools-title" }, "Werkzeuge"),
            operation
              ? h(
                  "span",
                  {
                    class: "badge warn",
                    title: `${operationBadge(operation)} läuft — oben fortsetzen oder abbrechen`,
                  },
                  operationBadge(operation),
                )
              : null,
            bisect
              ? h(
                  "span",
                  {
                    class: bisect.running ? "badge warn" : "badge ok",
                    title: bisect.running
                      ? "Bisect läuft — oben Gut/Schlecht werfen oder beenden"
                      : "Bisect-Ergebnis bereit — oben beenden",
                  },
                  BISECT_BADGE,
                )
              : null,
            stashCount > 0
              ? h(
                  "span",
                  { class: "badge", title: `${stashCount} Stash-Einträge` },
                  `Stash ${stashCount}`,
                )
              : null,
            conflict
              ? h(
                  "span",
                  { class: "badge warn", title: "Konflikt offen — oben auflösen oder abbrechen" },
                  "Konflikt",
                )
              : null,
          ),
        ]
      : [];
  return h(
    "nav",
    { class: "sidebar", "aria-label": "Bereiche" },
    ...views.map(([view, label, icon]) =>
      h(
        "button",
        {
          class: `side-item${state.view === view ? " active" : ""}`,
          "data-focus": `nav:${view}`,
          "aria-label": label,
          title: label,
          disabled: view !== "settings" && !state.snapshot,
          onclick: () => {
            if (view === "settings") {
              openSettings();
              return;
            }
            state.view = view;
            state.menu = null;
            requestRender();
          },
        },
        h("span", { class: "side-icon", "aria-hidden": "true" }, icon),
        h("span", { class: "side-label" }, label),
      ),
    ),
    ...tools,
  );
}
