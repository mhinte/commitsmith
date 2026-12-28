// Diff view preferences, kept per repository under one allowlisted key:
// `{ "<repo path>": { sideBySide, ignoreWhitespace, context } }`. Values are
// validated on read; a broken entry falls back to the defaults.

import { loadRaw, saveRaw, type StorageLike } from "../../state/persist";

export interface DiffPrefs {
  sideBySide: boolean;
  ignoreWhitespace: boolean;
  /** `null` is git's default of three context lines; `100000` means the whole file. */
  context: number | null;
}

export const DEFAULT_DIFF_PREFS: DiffPrefs = {
  sideBySide: false,
  ignoreWhitespace: false,
  context: null,
};

const KEY = "commitsmith.diff" as const;
const WHOLE_FILE = 100_000;
const MAX_CONTEXT = 100_000;

function validContext(value: unknown): value is number | null {
  return (
    value === null ||
    (typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= MAX_CONTEXT)
  );
}

function normalize(value: unknown): DiffPrefs | null {
  if (!value || typeof value !== "object") {
    return null;
  }
  const record = value as Record<string, unknown>;
  if (typeof record.sideBySide !== "boolean") {
    return null;
  }
  if (typeof record.ignoreWhitespace !== "boolean") {
    return null;
  }
  if (!validContext(record.context)) {
    return null;
  }
  return {
    sideBySide: record.sideBySide,
    ignoreWhitespace: record.ignoreWhitespace,
    context: record.context,
  };
}

function readAll(storage: StorageLike | null | undefined): Record<string, unknown> {
  const raw = loadRaw(KEY, storage);
  if (!raw) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(raw);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as Record<string, unknown>;
    }
  } catch {
    // A broken value is treated like no value.
  }
  return {};
}

export function readDiffPrefs(
  repo: string,
  storage?: StorageLike | null,
): DiffPrefs {
  const entry = readAll(storage)[repo];
  return normalize(entry) ?? { ...DEFAULT_DIFF_PREFS };
}

export function writeDiffPrefs(
  repo: string,
  prefs: DiffPrefs,
  storage?: StorageLike | null,
): void {
  const all = readAll(storage);
  all[repo] = {
    sideBySide: prefs.sideBySide,
    ignoreWhitespace: prefs.ignoreWhitespace,
    context: validContext(prefs.context) ? prefs.context : null,
  };
  try {
    saveRaw(KEY, JSON.stringify(all), storage);
  } catch {
    // saveRaw already swallows storage errors; a circular value cannot occur here.
  }
}

/** The next context step: default (3) → +20 → +20 … capped at the whole file. */
export function moreContext(current: number | null): number {
  const base = current ?? 3;
  const next = base + 20;
  return Math.min(next, WHOLE_FILE);
}

export const WHOLE_FILE_CONTEXT = WHOLE_FILE;
