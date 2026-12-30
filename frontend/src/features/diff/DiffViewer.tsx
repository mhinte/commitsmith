import { useEffect, useState } from "react";
import type { DiffDto } from "../../api";
import { diffNotice, diffStats, isEmptyDiff, parseDiff, type DiffLine, type Hunk } from "./diff";
import { pairHunk, sideNumber } from "./pair";
import {
  act,
  addDiffContext,
  requestRender,
  state,
  toggleDiffIgnoreWhitespace,
  toggleDiffSideBySide,
  wholeDiffFile,
} from "../../state/store";

export type StageMode = "stage" | "unstage";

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

function PickButton({
  active,
  selected,
  disabled,
  label,
  onToggle,
}: {
  active: boolean;
  selected: boolean;
  disabled: boolean;
  label: string;
  onToggle: () => void;
}) {
  if (!active) {
    return <span className="line-pick-space" aria-hidden="true" />;
  }
  return (
    <button
      type="button"
      className={`line-pick${selected ? " on" : ""}`}
      disabled={disabled}
      aria-pressed={selected}
      aria-label={label}
      title={label}
      onClick={onToggle}
    >
      {selected ? "✓" : ""}
    </button>
  );
}

function InlineRow({
  line,
  lineIndex,
  stageMode,
  disabled,
  selected,
  onToggle,
}: {
  line: DiffLine;
  lineIndex: number;
  stageMode: StageMode | null;
  disabled: boolean;
  selected: boolean;
  onToggle: (index: number) => void;
}) {
  if (line.kind === "meta") {
    return (
      <div className="diff-row meta">
        <span className="diff-text">{line.text}</span>
      </div>
    );
  }
  const changed = line.kind === "add" || line.kind === "del";
  const active = changed && stageMode !== null;
  return (
    <div className={`diff-row ${line.kind}${selected ? " picked" : ""}`}>
      <PickButton
        active={active}
        selected={selected}
        disabled={disabled}
        label={`Zeile ${stageMode === "unstage" ? "unstagen" : "stagen"}: ${line.text}`}
        onToggle={() => onToggle(lineIndex)}
      />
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

function SideCell({
  line,
  side,
  lineIndex,
  stageMode,
  disabled,
  selected,
  onToggle,
}: {
  line: DiffLine | null;
  side: "left" | "right";
  lineIndex: number;
  stageMode: StageMode | null;
  disabled: boolean;
  selected: boolean;
  onToggle: (index: number) => void;
}) {
  if (!line) {
    return (
      <div className="diff-cell empty">
        <span className="line-pick-space" aria-hidden="true" />
        <span className="diff-text"> </span>
      </div>
    );
  }
  const changed = line.kind === "add" || line.kind === "del";
  const active = changed && stageMode !== null;
  return (
    <div className={`diff-cell ${line.kind}${selected ? " picked" : ""}`}>
      <PickButton
        active={active}
        selected={selected}
        disabled={disabled}
        label={`Zeile ${stageMode === "unstage" ? "unstagen" : "stagen"}: ${line.text}`}
        onToggle={() => onToggle(lineIndex)}
      />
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

function hunkLineIndex(hunk: Hunk, line: DiffLine | null): number {
  return line ? hunk.lines.indexOf(line) : -1;
}

export function DiffViewer({
  diff,
  origin,
  stageMode = null,
}: {
  diff: DiffDto;
  origin?: string | null;
  stageMode?: StageMode | null;
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [focusMode, setFocusMode] = useState(false);
  const [picked, setPicked] = useState<Record<number, number[]>>({});
  const parsed = parseDiff(diff.text);
  const stats = diffStats(parsed);
  const notice = diffNotice(parsed, diff.truncated);
  const pathText = origin && origin !== diff.path ? `${origin} → ${diff.path}` : diff.path;
  const empty = parsed.notice === "merge" || parsed.binary || isEmptyDiff(parsed);
  const stageDisabledReason =
    stageMode === null
      ? null
      : state.diffIgnoreWhitespace
        ? "Mit „Leerzeichen ignorieren“ nicht verfügbar"
        : diff.truncated
          ? "Diff wurde gekürzt — Dateiaktionen nutzen"
          : null;
  const canStage = stageDisabledReason === null;
  const stageLocked = state.busy > 0;
  const isStage = stageMode === "unstage" ? "unstagen" : "stagen";

  useEffect(() => {
    setPicked({});
  }, [diff.path, diff.staged, diff.text]);

  useEffect(() => {
    if (!focusMode) {
      return;
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setFocusMode(false);
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [focusMode]);

  const toggleLine = (hunkIndex: number, lineIndex: number) => {
    setPicked((current) => {
      const next = new Set(current[hunkIndex] ?? []);
      if (next.has(lineIndex)) {
        next.delete(lineIndex);
      } else {
        next.add(lineIndex);
      }
      return { ...current, [hunkIndex]: [...next].sort((a, b) => a - b) };
    });
  };

  const applySelection = (hunkIndex: number, lines: number[]) => {
    if (!canStage || stageMode === null) {
      return;
    }
    const action =
      stageMode === "stage"
        ? ({
            action: "stage_selection",
            path: diff.path,
            hunk: hunkIndex,
            lines,
            context: state.diffContext,
          } as const)
        : ({
            action: "unstage_selection",
            path: diff.path,
            hunk: hunkIndex,
            lines,
            context: state.diffContext,
          } as const);
    void act(action);
  };

  return (
    <div className={`diff-viewer${focusMode ? " focus-mode" : ""}`}>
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
        <span className="grow" />
        <button
          type="button"
          className={`mini${focusMode ? " primary" : ""}`}
          aria-pressed={focusMode}
          title={focusMode ? "Fokusmodus beenden (Esc)" : "Diff im Fokusmodus groß anzeigen"}
          onClick={() => {
            setFocusMode(!focusMode);
          }}
        >
          {focusMode ? "Fokus beenden" : "Fokus"}
        </button>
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
            {stageMode !== null ? (
              <span
                className={`diff-stage-hint${canStage ? "" : " disabled"}`}
                title={stageDisabledReason ?? undefined}
              >
                {canStage ? `Zeilenaktionen: ${isStage}` : stageDisabledReason}
              </span>
            ) : null}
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
                {parsed.hunks.map((hunk, hunkIndex) => {
                  const selected = picked[hunkIndex] ?? [];
                  return (
                    <div key={`${hunk.header}-${hunkIndex}`} className="diff-hunk">
                      <div className="diff-hunk-head">
                        <span className="diff-hunk-title">{hunk.header}</span>
                        {stageMode !== null ? (
                          <span className="hunk-actions">
                            <button
                              type="button"
                              className="mini"
                              disabled={!canStage || stageLocked}
                              title={
                                stageDisabledReason ??
                                `Diesen Hunk ${isStage} (${stageMode === "unstage" ? "aus dem Index nehmen" : "in den Index legen"})`
                              }
                              onClick={() => applySelection(hunkIndex, [])}
                            >
                              Hunk {isStage}
                            </button>
                            {selected.length > 0 ? (
                              <button
                                type="button"
                                className="mini primary"
                                disabled={!canStage || stageLocked}
                                title={`${selected.length} ausgewählte Zeile(n) ${isStage}`}
                                onClick={() => applySelection(hunkIndex, selected)}
                              >
                                {selected.length} {selected.length === 1 ? "Zeile" : "Zeilen"}{" "}
                                {isStage}
                              </button>
                            ) : null}
                          </span>
                        ) : null}
                      </div>
                      {state.diffSideBySide
                        ? pairHunk(hunk).map((row, rowIndex) => {
                            const leftIndex = hunkLineIndex(hunk, row.left);
                            const rightIndex = hunkLineIndex(hunk, row.right);
                            if (row.left?.kind === "meta") {
                              return (
                                <div key={rowIndex} className="diff-row meta">
                                  <span className="diff-text">{row.left.text}</span>
                                </div>
                              );
                            }
                            const leftSelected = leftIndex >= 0 && selected.includes(leftIndex);
                            const rightSelected = rightIndex >= 0 && selected.includes(rightIndex);
                            return (
                              <div
                                key={rowIndex}
                                className={`diff-row side${leftSelected || rightSelected ? " picked" : ""}`}
                              >
                                <SideCell
                                  line={row.left}
                                  side="left"
                                  lineIndex={leftIndex}
                                  stageMode={canStage ? stageMode : null}
                                  disabled={stageLocked}
                                  selected={leftSelected}
                                  onToggle={(index) => toggleLine(hunkIndex, index)}
                                />
                                <SideCell
                                  line={row.right}
                                  side="right"
                                  lineIndex={rightIndex}
                                  stageMode={canStage ? stageMode : null}
                                  disabled={stageLocked}
                                  selected={rightSelected}
                                  onToggle={(index) => toggleLine(hunkIndex, index)}
                                />
                              </div>
                            );
                          })
                        : hunk.lines.map((line, lineIndex) => (
                            <InlineRow
                              key={`${line.kind}-${lineIndex}`}
                              line={line}
                              lineIndex={lineIndex}
                              stageMode={canStage ? stageMode : null}
                              disabled={stageLocked}
                              selected={selected.includes(lineIndex)}
                              onToggle={(index) => toggleLine(hunkIndex, index)}
                            />
                          ))}
                    </div>
                  );
                })}
              </>
            )}
          </div>
        </>
      ) : null}
    </div>
  );
}
