// Client-side history filter: the loaded window is searched in the browser
// (no server action); the counter shows the filtered amount.

import type { HistoryEntryDto } from "../../api";
import { entryLabel } from "../../format";

export function filterEntries(entries: HistoryEntryDto[], query: string): HistoryEntryDto[] {
  const needle = query.trim().toLowerCase();
  if (!needle) {
    return entries;
  }
  return entries.filter(
    (entry) =>
      entryLabel(entry).toLowerCase().includes(needle) ||
      entry.author.toLowerCase().includes(needle),
  );
}
