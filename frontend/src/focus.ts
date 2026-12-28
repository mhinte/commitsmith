// Pure caret arithmetic for the focus restorer (no DOM here, so it can be tested).

/** A text selection: start and end offset. */
export type Caret = [number, number];

/**
 * The selection to restore in a rebuilt input: the remembered one wins, the
 * fresh element's own start is the fallback (its end is not trusted — a
 * re-created textarea reports its default position).
 */
export function chooseCaret(saved: Caret | null, current: Caret | null): Caret | null {
  const start = saved?.[0] ?? current?.[0] ?? null;
  if (start === null) {
    return null;
  }
  const end = saved?.[1] ?? start;
  return [start, end];
}
