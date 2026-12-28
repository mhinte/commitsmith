// History: client-side search over the loaded window on the left; on the
// right the facts of the selected commit and the collapsible release card
// (basis switch, plan text, export).

import { arrowsMoveRows, h } from "../dom";
import type { Basis, HistoryEntryDto, Snapshot } from "../api";
import { panel } from "../components/panel";
import { diffView } from "../features/diff/view";
import { bisectActive, bisectLockHint, bisectStartBlocker } from "../features/git/bisect";
import { filterEntries } from "../features/history/search";
import { entryLabel } from "../format";
import {
  act,
  askBisectStart,
  askCherryPick,
  askUndo,
  diffOptions,
  openReleasePreview,
  openResetDialog,
  openTagConfirm,
  requestRender,
  setAutoTag,
  setHistoryBasis,
  state,
} from "../state/store";

function entryDetail(snapshot: Snapshot, entry: HistoryEntryDto | null): HTMLElement {
  if (!entry) {
    return panel("Commit", h("div", { class: "empty" }, "keinen Commit ausgewählt"));
  }
  const header = entry.kind
    ? `${entry.kind}${entry.scope ? `(${entry.scope})` : ""}: ${entry.summary}`
    : entry.summary;
  const fact = (label: string, value: string) =>
    h("div", { class: "fact" }, h("span", { class: "fact-label" }, label), h("span", { class: "fact-value" }, value));
  const detail = snapshot.commit?.id === entry.id ? snapshot.commit : null;
  const bisecting = bisectActive(snapshot);
  const startBlocker = bisectStartBlocker(snapshot);
  const headShort = snapshot.history.entries[0]?.short_id ?? "HEAD";
  const children: (HTMLElement | null)[] = [
    h("div", { class: "commit-header" }, header),
    fact("Datum", entry.date),
    fact("Autor", entry.author),
    h(
      "div",
      { class: "row history-commit-actions" },
      h(
        "button",
        {
          "data-focus": "commit:cherry-pick",
          disabled: snapshot.conflict != null || bisecting || state.busy > 0,
          title: bisectLockHint(
            snapshot.conflict
              ? "Konflikt lösen oder abbrechen"
              : "Diesen Commit als neuen Commit auf HEAD anwenden",
            bisecting,
          ),
          onclick: () => askCherryPick(entry.id, entry.short_id),
        },
        "Auf HEAD anwenden",
      ),
      h(
        "button",
        {
          "data-focus": "bisect:start-good",
          disabled: startBlocker !== null || state.busy > 0,
          title: startBlocker ?? `Diesen Commit als gut testen — HEAD (${headShort}) gilt als schlecht`,
          onclick: () => askBisectStart(entry),
        },
        "Diesen Commit als gut testen",
      ),
    ),
  ];
  if (entry.mark) {
    children.push(
      h(
        "div",
        { class: "mark" },
        h("span", { class: `chip sev-${entry.mark.severity}` }, entry.mark.severity),
        ...entry.mark.issues.map((issue) =>
          h("div", { class: `sev-${issue.severity} mono` }, `${issue.field}: ${issue.message}`),
        ),
      ),
    );
  }
  if (detail) {
    if (detail.body.trim()) {
      children.push(h("pre", { class: "commit-body" }, detail.body));
    }
    if (detail.merge) {
      children.push(h("div", { class: "notice" }, "Merge-Commit — kein Diff"));
    }
    const files = h("div", {
      class: "list commit-files",
      role: "listbox",
      "aria-label": "Dateien des Commits",
      onkeydown: arrowsMoveRows,
    });
    for (const file of detail.files) {
      const selected = detail.diff?.path === file.path;
      files.append(
        h(
          "button",
          {
            class: `list-row${selected ? " selected" : ""}`,
            role: "option",
            "aria-selected": selected ? "true" : "false",
            "data-list-row": true,
            "data-focus": `history-file:${file.path}`,
            title: `Diff laden: ${file.origin ? `${file.origin} → ` : ""}${file.path}`,
            onclick: () => {
              state.diffCollapsed = false;
              void act({
                action: "history_diff",
                id: detail.id,
                path: file.path,
                ...diffOptions(),
              });
            },
          },
          h("span", { class: "grow mono" }, file.origin ? `${file.origin} → ${file.path}` : file.path),
          h(
            "span",
            { class: "file-stat", title: `${file.add} hinzugefügt, ${file.del} entfernt` },
            h("span", { class: "add" }, `+${file.add}`),
            h("span", { class: "del" }, `−${file.del}`),
          ),
        ),
      );
    }
    if (detail.files.length === 0) {
      files.append(h("div", { class: "empty" }, "keine Dateien"));
    }
    children.push(files);
    if (detail.diff) {
      const origin = detail.files.find((file) => file.path === detail.diff?.path)?.origin ?? null;
      children.push(
        h(
          "div",
          { class: "diff-panel commit-diff" },
          h("h2", {}, `Diff · ${detail.diff.path}`),
          state.busy > 0 ? h("div", { class: "loading-bar" }, "lade …") : null,
          diffView({ diff: detail.diff, origin }),
        ),
      );
    }
  }
  return panel(`Commit · ${entry.short_id}`, ...children);
}

function releaseCard(snapshot: Snapshot): HTMLElement {
  const plan = snapshot.plan;
  const bases: [Basis, string][] = [
    ["auto", "auto"],
    ["tag", "seit Tag"],
    ["branch", "Branch"],
    ["recent", "letzte 20"],
  ];
  const active = plan?.basis?.kind ?? null;
  const body = state.releaseOpen
    ? [
        h(
          "div",
          { class: "row" },
          ...bases.map(([basis, label]) =>
            h(
              "button",
              {
                class: `mini${basis === active ? " primary" : ""}`,
                "data-focus": `history-basis:${basis}`,
                onclick: () => {
                  setHistoryBasis(basis);
                },
              },
              label,
            ),
          ),
          h("span", { class: "grow" }),
          h(
            "button",
            { "data-focus": "release:preview", onclick: openReleasePreview },
            "Vorschau…",
          ),
        ),
        plan
          ? h(
              "div",
              { class: "release-body" },
              h("div", { class: "hint" }, plan.headline),
              h("pre", {}, plan.lines.join("\n")),
            )
          : h("div", { class: "empty" }, "keine Release-Notes"),
        tagSection(snapshot),
      ]
    : [];
  const label = plan?.label ? ` · ${plan.label}` : "";
  return h(
    "div",
    { class: "panel release-card" },
    h(
      "div",
      { class: "card-head" },
      h("h2", {}, `Release-Notes${label}`),
      h(
        "button",
        {
          class: "mini",
          "data-focus": "release:toggle",
          "aria-expanded": state.releaseOpen ? "true" : "false",
          onclick: () => {
            state.releaseOpen = !state.releaseOpen;
            requestRender();
          },
        },
        state.releaseOpen ? "einklappen" : "aufklappen",
      ),
    ),
    ...body,
  );
}

/** `0.6.0`/`v0.6.0` → `v0.6.0`; anything else stays trimmed and fails later. */
function normalizeTagVersion(raw: string): string {
  const trimmed = raw.trim();
  const match = trimmed.match(/^v?(\d+)\.(\d+)\.(\d+)$/);
  return match ? `v${match[1]}.${match[2]}.${match[3]}` : trimmed;
}

/** The tag block of the release card: suggestion, manual button, auto switch. */
function tagSection(snapshot: Snapshot): HTMLElement | null {
  const suggestion = snapshot.tag_suggestion;
  if (!suggestion) {
    return null;
  }
  const suggested = `v${suggestion.next}`;
  const prefix = suggestion.prefix ?? "";
  const draftKey = `${snapshot.repo?.path ?? ""}|${suggested}`;
  const draft = state.tagDraftFor === draftKey ? state.tagDraft : suggested;
  const version = normalizeTagVersion(draft) || suggested;
  const versionOk = /^v\d+\.\d+\.\d+$/.test(version);
  const tag = versionOk ? `${prefix}${version}` : version;
  const current = suggestion.current ? `${prefix}v${suggestion.current}` : "kein Tag";
  const headline =
    suggestion.bump === "none"
      ? `${current} — keine neuen Release-Commits`
      : `${current} → ${tag} (${suggestion.bump})`;
  const disabled =
    draft.trim() === "" || !versionOk || (suggestion.exists && version === suggested);
  return h(
    "div",
    { class: "release-tags" },
    h("div", { class: "row" }, h("span", { class: "hint" }, headline)),
    h(
      "div",
      { class: "row" },
      h("input", {
        type: "text",
        class: "tag-input",
        "data-focus": "tag:name",
        "aria-label": "Tag-Name (Version)",
        placeholder: suggested,
        value: draft,
        title: "SemVer mit oder ohne v — z. B. v1.2.3",
        oninput: (event: Event) => {
          const value = (event.target as HTMLInputElement).value;
          state.tagDraftFor = draftKey;
          state.tagDraft = value;
        },
      }),
      h(
        "button",
        {
          "data-focus": "tag:set",
          disabled,
          onclick: () => openTagConfirm(version, tag),
        },
        `Tag ${tag} setzen`,
      ),
    ),
    h(
      "label",
      { class: "row tag-auto" },
      h("input", {
        type: "checkbox",
        "data-focus": "tag:auto",
        checked: state.autoTag,
        onchange: (event: Event) => {
          setAutoTag((event.target as HTMLInputElement).checked);
        },
      }),
      h("span", {}, "Automatisch nach Commit taggen"),
      h(
        "span",
        { class: "hint" },
        suggestion.on_default_branch
          ? "nur lokal, nur bump-würdige Commits"
          : "nur auf dem Standard-Branch — hier nur manuell",
      ),
    ),
    snapshot.created_tag
      ? h(
          "div",
          { class: "hint" },
          `Tag ${snapshot.created_tag} lokal gesetzt — veröffentlichen mit `,
          h("code", {}, `git push origin ${snapshot.created_tag}`),
        )
      : null,
  );
}

function reflogPanel(snapshot: Snapshot): HTMLElement {
  const entries = snapshot.reflog ?? [];
  const bisecting = bisectActive(snapshot);
  const disabled = snapshot.conflict != null || bisecting || state.busy > 0;
  const list = h("div", { class: "list reflog-list", "aria-label": "Reflog" });
  for (const entry of entries) {
    list.append(
      h(
        "div",
        { class: "reflog-row" },
        h("span", { class: "mono reflog-id", title: entry.id }, entry.short_id),
        entry.action ? h("span", { class: "badge" }, entry.action) : null,
        h("span", { class: "grow mono reflog-summary", title: entry.summary }, entry.summary),
        h(
          "button",
          {
            class: "mini",
            "data-focus": `reflog:reset:${entry.id}`,
            disabled,
            title: bisectLockHint("Branch auf diesen Stand zurücksetzen", bisecting),
            onclick: () => openResetDialog(entry),
          },
          "hierher",
        ),
      ),
    );
  }
  if (entries.length === 0) {
    list.append(h("div", { class: "empty" }, "kein Reflog"));
  }
  return panel("Reflog", list);
}

const SVG_NS = "http://www.w3.org/2000/svg";

/** Severity as a real icon (with a screen-reader label), not a text word. */
function severityIcon(severity: string): HTMLElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  svg.classList.add("badge-icon");
  const mark = document.createElementNS(SVG_NS, severity === "warning" ? "path" : "circle");
  if (severity === "info") {
    mark.setAttribute("cx", "8");
    mark.setAttribute("cy", "8");
    mark.setAttribute("r", "6.5");
  } else {
    mark.setAttribute("d", "M8 1.5 15 14H1Z");
    mark.setAttribute("stroke", "currentColor");
    mark.setAttribute("stroke-width", "1.5");
    mark.setAttribute("stroke-linejoin", "round");
    mark.setAttribute("fill", "none");
  }
  svg.append(mark);
  const letter = document.createElementNS(SVG_NS, "text");
  letter.setAttribute("x", "8");
  letter.setAttribute("y", severity === "info" ? "11" : "11.5");
  letter.setAttribute("text-anchor", "middle");
  letter.setAttribute("font-size", "9");
  letter.setAttribute("font-weight", "700");
  letter.setAttribute("fill", "currentColor");
  letter.textContent = severity === "info" ? "i" : "!";
  svg.append(letter);
  return svg as unknown as HTMLElement;
}

export function historyView(snapshot: Snapshot): HTMLElement {
  const filtered = filterEntries(snapshot.history.entries, state.historyQuery);
  const selected =
    snapshot.history.entries.find((entry) => entry.id === snapshot.history.selected) ?? null;

  const search = h("input", {
    type: "search",
    class: "history-search",
    "data-focus": "history-search",
    placeholder: "Commits durchsuchen …",
    value: state.historyQuery,
    oninput: (event: Event) => {
      state.historyQuery = (event.target as HTMLInputElement).value;
      requestRender();
    },
  });

  const list = h("div", {
    class: "list history-list",
    role: "listbox",
    "aria-label": "Commits",
    "data-scroll": "history-list",
    onkeydown: arrowsMoveRows,
  });
  for (const entry of filtered) {
    const severity = entry.mark ? entry.mark.severity : "info";
    list.append(
      h(
        "button",
        {
          class: `list-row${snapshot.history.selected === entry.id ? " selected" : ""}`,
          role: "option",
          "aria-selected": snapshot.history.selected === entry.id ? "true" : "false",
          "data-list-row": true,
          "data-focus": `history:${entry.id}`,
          "aria-label": entry.mark
            ? `Meldung: ${entry.mark.severity} — ${entryLabel(entry)}`
            : entryLabel(entry),
          onclick: () => {
            state.diffCollapsed = false;
            void act({ action: "history_select", id: entry.id });
          },
        },
        entry.mark
          ? h(
              "span",
              {
                class: `badge sev-${severity}`,
                title: `Meldung: ${entry.mark.severity}`,
              },
              severityIcon(severity),
              h("span", { class: "sr-only" }, entry.mark.severity),
            )
          : h("span", { class: "muted" }, "—"),
        h("span", { class: "grow" }, entryLabel(entry)),
        h("span", { class: "muted" }, entry.date),
      ),
    );
  }
  if (filtered.length === 0) {
    list.append(
      h(
        "div",
        { class: "empty" },
        snapshot.history.entries.length === 0 ? "keine Commits" : "keine Commits im Filter",
      ),
    );
  }

  const bisecting = bisectActive(snapshot);
  const undoRow = h(
    "div",
    { class: "row history-actions" },
    h(
      "button",
      {
        "data-focus": "history:undo",
        disabled: snapshot.conflict != null || bisecting || state.busy > 0,
        title: bisectLockHint(
          snapshot.conflict
            ? "Konflikt lösen oder abbrechen"
            : "Letzten Commit weich zurücknehmen (reset --soft HEAD~1)",
          bisecting,
        ),
        onclick: askUndo,
      },
      "Letzten Commit rückgängig",
    ),
  );

  return h(
    "div",
    { class: "split history-split" },
    panel(`History (${filtered.length} von ${snapshot.history.total})`, undoRow, search, list),
    h(
      "div",
      { class: "history-side", "data-scroll": "history-side" },
      entryDetail(snapshot, selected),
      reflogPanel(snapshot),
      releaseCard(snapshot),
    ),
  );
}
