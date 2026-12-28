// The diff viewer: file header, toolbar, hunks. Inline or side by side;
// everything is text nodes and tokens, no innerHTML.

import type { DiffDto } from "../../api";
import { h } from "../../dom";
import { menu } from "../../components/menu";
import {
  addDiffContext,
  closeMenu,
  requestRender,
  state,
  toggleDiffIgnoreWhitespace,
  toggleDiffSideBySide,
  toggleMenu,
  wholeDiffFile,
} from "../../state/store";
import { diffNotice, diffStats, isEmptyDiff, parseDiff, type DiffLine, type Hunk, type ParsedDiff } from "./diff";
import { pairHunk, sideNumber } from "./pair";

export interface DiffViewProps {
  diff: DiffDto;
  /** The old path of a rename, when the caller knows it. */
  origin?: string | null;
}

function copyText(text: string): void {
  if (navigator.clipboard) {
    void navigator.clipboard.writeText(text).catch(() => {
      // Writing the clipboard needs a secure context; nothing to report here.
    });
  }
}

function openRaw(text: string): void {
  const blob = new Blob([text], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  window.open(url, "_blank", "noopener");
  window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function header(diff: DiffDto, parsed: ParsedDiff, origin: string | null | undefined): HTMLElement {
  const stats = diffStats(parsed);
  const pathText = origin && origin !== diff.path ? `${origin} → ${diff.path}` : diff.path;
  return h(
    "div",
    { class: "diff-head" },
    h(
      "button",
      {
        class: "mini diff-collapse",
        "data-focus": "diff:collapse",
        "aria-expanded": state.diffCollapsed ? "false" : "true",
        title: state.diffCollapsed ? "Diff aufklappen" : "Diff einklappen",
        onclick: () => {
          state.diffCollapsed = !state.diffCollapsed;
          requestRender();
        },
      },
      state.diffCollapsed ? "▸" : "▾",
    ),
    h("span", { class: "diff-path mono" }, pathText),
    h("span", { class: "diff-stat add", title: `${stats.add} Zeilen hinzugefügt` }, `+${stats.add}`),
    h("span", { class: "diff-stat del", title: `${stats.del} Zeilen entfernt` }, `−${stats.del}`),
  );
}

function toolbar(diff: DiffDto): HTMLElement {
  const context = state.diffContext ?? 3;
  return h(
    "div",
    { class: "diff-tools" },
    h(
      "button",
      {
        class: `mini${state.diffSideBySide ? "" : " primary"}`,
        "data-focus": "diff:inline",
        "aria-pressed": state.diffSideBySide ? "false" : "true",
        onclick: () => {
          if (state.diffSideBySide) {
            toggleDiffSideBySide();
          }
        },
      },
      "Inline",
    ),
    h(
      "button",
      {
        class: `mini${state.diffSideBySide ? " primary" : ""}`,
        "data-focus": "diff:split",
        "aria-pressed": state.diffSideBySide ? "true" : "false",
        onclick: () => {
          if (!state.diffSideBySide) {
            toggleDiffSideBySide();
          }
        },
      },
      "Seite an Seite",
    ),
    h(
      "label",
      { class: "diff-option" },
      h("input", {
        type: "checkbox",
        "data-focus": "diff:whitespace",
        checked: state.diffIgnoreWhitespace,
        onchange: () => toggleDiffIgnoreWhitespace(),
      }),
      "Leerzeichen ignorieren",
    ),
    h("span", { class: "diff-context mono", title: "Kontextzeilen" }, `Kontext: ${context}`),
    h(
      "button",
      { class: "mini", "data-focus": "diff:more", onclick: () => addDiffContext() },
      "＋20 Zeilen",
    ),
    h(
      "button",
      { class: "mini", "data-focus": "diff:whole", onclick: () => wholeDiffFile() },
      "Ganze Datei",
    ),
    h("span", { class: "grow" }),
    menu({
      id: "diff",
      label: "⚙",
      title: "Diff-Werkzeuge",
      open: state.menu === "diff",
      onToggle: () => toggleMenu("diff"),
      onClose: () => closeMenu(),
      items: [
        {
          key: "copy",
          label: "Pfad kopieren",
          onSelect: () => {
            closeMenu();
            copyText(diff.path);
          },
        },
        {
          key: "raw",
          label: "Rohdiff in neuem Tab",
          onSelect: () => {
            closeMenu();
            openRaw(diff.text);
          },
        },
      ],
    }),
  );
}

function sign(line: DiffLine): string {
  if (line.kind === "add") {
    return "+";
  }
  if (line.kind === "del") {
    return "−";
  }
  return " ";
}

function number(value: number | null): string {
  return value === null ? "" : String(value);
}

function inlineRow(line: DiffLine): HTMLElement {
  if (line.kind === "meta") {
    return h("div", { class: "diff-row meta" }, h("span", { class: "diff-text" }, line.text));
  }
  return h(
    "div",
    { class: `diff-row ${line.kind}` },
    h("span", { class: "ln old", "aria-hidden": "true" }, number(line.oldNo)),
    h("span", { class: "ln new", "aria-hidden": "true" }, number(line.newNo)),
    h("span", { class: "sign", "aria-hidden": "true" }, sign(line)),
    h("span", { class: "diff-text" }, line.text),
  );
}

function sideCell(line: DiffLine | null, side: "left" | "right"): HTMLElement {
  if (!line) {
    return h("div", { class: "diff-cell empty" }, h("span", { class: "diff-text" }, " "));
  }
  // A context line carries both numbers; each half of the split view shows its
  // own side, so the old column never borrows the new line number.
  const numberForSide = sideNumber(line, side);
  return h(
    "div",
    { class: `diff-cell ${line.kind}` },
    h("span", { class: "ln new", "aria-hidden": "true" }, number(numberForSide)),
    h("span", { class: "sign", "aria-hidden": "true" }, sign(line)),
    h("span", { class: "diff-text" }, line.text),
  );
}

function sideBySide(hunk: Hunk): HTMLElement[] {
  return pairHunk(hunk).map((row) => {
    if (row.left && row.left.kind === "meta") {
      return h("div", { class: "diff-row meta" }, h("span", { class: "diff-text" }, row.left.text));
    }
    return h(
      "div",
      { class: "diff-row side" },
      sideCell(row.left, "left"),
      sideCell(row.right, "right"),
    );
  });
}

/** The hunks and every empty state of one loaded diff. */
export function diffBody(diff: DiffDto): HTMLElement {
  const parsed = parseDiff(diff.text);
  const body = h("div", {
    class: "diff-body",
    role: "region",
    "aria-label": "Diff",
    "data-scroll": "diff",
  });
  const notice = diffNotice(parsed, diff.truncated);
  if (parsed.notice === "merge" || parsed.binary || isEmptyDiff(parsed)) {
    body.append(h("div", { class: "empty" }, notice ?? "keine Änderungen"));
    return body;
  }
  if (notice) {
    body.append(h("div", { class: "diff-notice", role: "status" }, notice));
  }
  for (const hunk of parsed.hunks) {
    body.append(h("div", { class: "diff-hunk", title: "Hunk" }, hunk.header));
    if (state.diffSideBySide) {
      body.append(...sideBySide(hunk));
    } else {
      for (const line of hunk.lines) {
        body.append(inlineRow(line));
      }
    }
  }
  return body;
}

/** The complete viewer for one file: header, toolbar, body (unless folded). */
export function diffView(props: DiffViewProps): HTMLElement {
  const parsed = parseDiff(props.diff.text);
  const viewer = h("div", { class: "diff-viewer" }, header(props.diff, parsed, props.origin));
  if (!state.diffCollapsed) {
    viewer.append(toolbar(props.diff), diffBody(props.diff));
  }
  return viewer;
}
