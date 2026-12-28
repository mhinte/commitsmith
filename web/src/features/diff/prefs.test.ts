import { describe, expect, it } from "vitest";
import type { StorageLike } from "../../state/persist";
import { DEFAULT_DIFF_PREFS, moreContext, readDiffPrefs, WHOLE_FILE_CONTEXT, writeDiffPrefs } from "./prefs";

function memoryStorage(): StorageLike & { dump: Map<string, string> } {
  const dump = new Map<string, string>();
  return {
    dump,
    getItem: (key) => dump.get(key) ?? null,
    setItem: (key, value) => {
      dump.set(key, value);
    },
    removeItem: (key) => {
      dump.delete(key);
    },
  };
}

describe("diff preferences", () => {
  it("round-trips per repository and keeps other repositories", () => {
    const storage = memoryStorage();
    writeDiffPrefs("/repos/a", { sideBySide: true, ignoreWhitespace: true, context: 23 }, storage);
    writeDiffPrefs("/repos/b", { sideBySide: false, ignoreWhitespace: false, context: null }, storage);
    expect(readDiffPrefs("/repos/a", storage)).toEqual({
      sideBySide: true,
      ignoreWhitespace: true,
      context: 23,
    });
    expect(readDiffPrefs("/repos/b", storage)).toEqual(DEFAULT_DIFF_PREFS);
    expect(readDiffPrefs("/repos/c", storage)).toEqual(DEFAULT_DIFF_PREFS);
    writeDiffPrefs("/repos/a", { sideBySide: false, ignoreWhitespace: false, context: null }, storage);
    expect(readDiffPrefs("/repos/a", storage)).toEqual(DEFAULT_DIFF_PREFS);
  });

  it("falls back to the defaults on broken JSON or an invalid entry", () => {
    const storage = memoryStorage();
    storage.dump.set("commitsmith.diff", "{not json");
    expect(readDiffPrefs("/repos/a", storage)).toEqual(DEFAULT_DIFF_PREFS);
    storage.dump.set(
      "commitsmith.diff",
      JSON.stringify({ "/repos/a": { sideBySide: "yes", ignoreWhitespace: false, context: null } }),
    );
    expect(readDiffPrefs("/repos/a", storage)).toEqual(DEFAULT_DIFF_PREFS);
    storage.dump.set(
      "commitsmith.diff",
      JSON.stringify({ "/repos/a": { sideBySide: true, ignoreWhitespace: false, context: -1 } }),
    );
    expect(readDiffPrefs("/repos/a", storage)).toEqual(DEFAULT_DIFF_PREFS);
    storage.dump.set(
      "commitsmith.diff",
      JSON.stringify({ "/repos/a": { sideBySide: true, ignoreWhitespace: false, context: 2.5 } }),
    );
    expect(readDiffPrefs("/repos/a", storage)).toEqual(DEFAULT_DIFF_PREFS);
  });

  it("clamps a context value that is too large when writing", () => {
    const storage = memoryStorage();
    writeDiffPrefs("/repos/a", { sideBySide: false, ignoreWhitespace: false, context: 999_999 }, storage);
    expect(readDiffPrefs("/repos/a", storage).context).toBeNull();
  });

  it("steps the context by twenty lines from the default of three", () => {
    expect(moreContext(null)).toBe(23);
    expect(moreContext(23)).toBe(43);
    expect(moreContext(WHOLE_FILE_CONTEXT)).toBe(WHOLE_FILE_CONTEXT);
    expect(moreContext(WHOLE_FILE_CONTEXT - 5)).toBe(WHOLE_FILE_CONTEXT);
  });
});
