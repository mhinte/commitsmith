// Pure state transitions of the repository dialog. The sequence number guards
// against an older listing answer overwriting a newer one, and a failed jump
// keeps what the user typed in the path field.

import type { BrowseDto } from "../../api";

export interface PickerState {
  data: BrowseDto | null;
  error: string | null;
  loading: boolean;
  /** What the path field shows: the typed value until a listing succeeds. */
  input: string;
  /** Request sequence; answers for an older number are dropped. */
  seq: number;
}

export function openedPicker(seq = 0): PickerState {
  return { data: null, error: null, loading: true, input: "", seq };
}

/** A new listing request: keeps the previous listing visible, bumps the sequence. */
export function beginBrowse(current: PickerState | null, path: string | null): PickerState {
  const base = current ?? openedPicker();
  return {
    data: base.data,
    error: null,
    loading: true,
    input: path ?? base.input,
    seq: base.seq + 1,
  };
}

export type BrowseOutcome = { data: BrowseDto; error?: undefined } | { data?: undefined; error: string };

/** Applies an answer unless a newer request has started in the meantime. */
export function settleBrowse(current: PickerState, seq: number, outcome: BrowseOutcome): PickerState {
  if (current.seq !== seq) {
    return current;
  }
  if (outcome.data) {
    return { ...current, data: outcome.data, error: null, loading: false, input: outcome.data.path };
  }
  return { ...current, error: outcome.error ?? "", loading: false };
}
