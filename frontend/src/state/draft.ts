// Typed text that has not reached the server yet. A live reload or a render
// triggered by a connection change reads the draft from here, so a field is
// never reset to the server value while the user is still typing.

const drafts = new Map<string, string>();

export function draftOf(field: string): string | undefined {
  return drafts.get(field);
}

export function setDraft(field: string, value: string): void {
  drafts.set(field, value);
}

/** Clears the draft only when it still holds the value that was sent. */
export function clearDraft(field: string, value?: string): void {
  if (value === undefined || drafts.get(field) === value) {
    drafts.delete(field);
  }
}

export function clearAllDrafts(): void {
  drafts.clear();
}
