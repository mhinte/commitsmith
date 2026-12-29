import { useState } from "react";
import type { DiffDto } from "../../api";
import { diffNotice, diffStats, isEmptyDiff, parseDiff, type DiffLine } from "./diff";
import { pairHunk, sideNumber } from "./pair";
import {
  addDiffContext,
  requestRender,
  state,
  toggleDiffIgnoreWhitespace,
  toggleDiffSideBySide,
  wholeDiffFile,
} from "../../state/store";

function copyText(text: string): void {
  if (navigator.clipboard) {
    void navigator.clipboard.writeText(text).catch(() => {});
  }
}

function openRaw(text: string): void {
  const blob = new Blob([text], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  window.open(url, "_blank", "noopener");
  window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function sign(line: DiffLine): string {
  return line.kind === "add" ? "+" : line.kind === "del" ? "−" : " ";
}

function lineNo(value: number | null): string {
  return value === null ? "" : String(value);
}

function InlineRow({ line }: { line: DiffLine }) {
  if (line.kind === "meta") {
    return (
      <div className="diff-row meta">
        <span className="diff-text">{line.text}</span>
      </div>
    );
  }
  return (
    <div className={`diff-row ${line.kind}`}>
      <span className="ln old" aria-hidden="true">
        {lineNo(line.oldNo)}
      </span>
      <span className="ln new" aria-hidden="true">
        {lineNo(line.newNo)}
      </span>
      <span className="sign" aria-hidden="true">
        {sign(line)}
      </span>
      <span className="diff-text">{line.text}</span>
    </div>
  );
}

function SideCell({ line, side }: { line: DiffLine | null; side: "left" | "right" }) {
  if (!line) {
    return (
      <div className="diff-cell empty">
        <span className="diff-text"> </span>
      </div>
    );
  }
  return (
    <div className={`diff-cell ${line.kind}`}>
      <span className="ln new" aria-hidden="true">
        {lineNo(sideNumber(line, side))}
      </span>
      <span className="sign" aria-hidden="true">
        {sign(line)}
      </span>
      <span className="diff-text">{line.text}</span>
    </div>
  );
}

export function DiffViewer({ diff, origin }: { diff: DiffDto; origin?: string | null }) {
  const [menuOpen, setMenuOpen] = useState(false);
  const parsed = parseDiff(diff.text);
  const stats = diffStats(parsed);
  const notice = diffNotice(parsed, diff.truncated);
  const pathText = origin && origin !== diff.path ? `${origin} → ${diff.path}` : diff.path;
  const empty = parsed.notice === "merge" || parsed.binary || isEmptyDiff(parsed);

  return (
    <div className="diff-viewer">
      <div className="diff-head">
        <button
          type="button"
          className="mini diff-collapse"
          aria-expanded={!state.diffCollapsed}
          title={state.diffCollapsed ? "Diff aufklappen" : "Diff einklappen"}
          onClick={() => {
            state.diffCollapsed = !state.diffCollapsed;
            requestRender();
          }}
        >
          {state.diffCollapsed ? "▸" : "▾"}
        </button>
        <span className="diff-path mono">{pathText}</span>
        <span className="diff-stat add" title={`${stats.add} Zeilen hinzugefügt`}>
          +{stats.add}
        </span>
        <span className="diff-stat del" title={`${stats.del} Zeilen entfernt`}>
          −{stats.del}
        </span>
      </div>
      {!state.diffCollapsed ? (
        <>
          <div className="diff-tools">
            <button
              type="button"
              className={`mini${state.diffSideBySide ? "" : " primary"}`}
              aria-pressed={!state.diffSideBySide}
              onClick={() => {
                if (state.diffSideBySide) toggleDiffSideBySide();
              }}
            >
              Inline
            </button>
            <button
              type="button"
              className={`mini${state.diffSideBySide ? " primary" : ""}`}
              aria-pressed={state.diffSideBySide}
              onClick={() => {
                if (!state.diffSideBySide) toggleDiffSideBySide();
              }}
            >
              Seite an Seite
            </button>
            <label className="diff-option">
              <input
                type="checkbox"
                checked={state.diffIgnoreWhitespace}
                onChange={() => toggleDiffIgnoreWhitespace()}
              />
              Leerzeichen ignorieren
            </label>
            <span className="diff-context mono" title="Kontextzeilen">
              Kontext: {state.diffContext ?? 3}
            </span>
            <button type="button" className="mini" onClick={() => addDiffContext()}>
              ＋20 Zeilen
            </button>
            <button type="button" className="mini" onClick={() => wholeDiffFile()}>
              Ganze Datei
            </button>
            <span className="grow" />
            <details
              className="diff-menu"
              open={menuOpen}
              onToggle={(event) => setMenuOpen((event.target as HTMLDetailsElement).open)}
            >
              <summary className="mini" title="Diff-Werkzeuge" aria-label="Diff-Werkzeuge">
                ⚙
              </summary>
              <div className="diff-menu-pop">
                <button
                  type="button"
                  onClick={() => {
                    copyText(diff.path);
                    setMenuOpen(false);
                  }}
                >
                  Pfad kopieren
                </button>
                <button
                  type="button"
                  onClick={() => {
                    openRaw(diff.text);
                    setMenuOpen(false);
                  }}
                >
                  Rohdiff in neuem Tab
                </button>
              </div>
            </details>
          </div>
          <div className="diff-body" role="region" aria-label="Diff">
            {empty ? (
              <div className="empty">{notice ?? "keine Änderungen"}</div>
            ) : (
              <>
                {notice ? (
                  <div className="diff-notice" role="status">
                    {notice}
                  </div>
                ) : null}
                {parsed.hunks.map((hunk, hunkIndex) => (
                  <div key={`${hunk.header}-${hunkIndex}`} className="diff-hunk">
                    {hunk.header}
                    {state.diffSideBySide
                      ? pairHunk(hunk).map((row, rowIndex) =>
                          row.left?.kind === "meta" ? (
                            <div key={rowIndex} className="diff-row meta">
                              <span className="diff-text">{row.left.text}</span>
                            </div>
                          ) : (
                            <div key={rowIndex} className="diff-row side">
                              <SideCell line={row.left} side="left" />
                              <SideCell line={row.right} side="right" />
                            </div>
                          ),
                        )
                      : hunk.lines.map((line, lineIndex) => (
                          <InlineRow key={`${line.kind}-${lineIndex}`} line={line} />
                        ))}
                  </div>
                ))}
              </>
            )}
          </div>
        </>
      ) : null}
    </div>
  );
}
