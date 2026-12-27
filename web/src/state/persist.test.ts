import { describe, expect, it } from "vitest";
import { isStoredKey, loadRaw, saveRaw, type StorageLike } from "./persist";

function fakeStorage(initial: Record<string, string> = {}): StorageLike & { data: Record<string, string> } {
  const data = { ...initial };
  return {
    data,
    getItem: (key) => data[key] ?? null,
    setItem: (key, value) => {
      data[key] = value;
    },
    removeItem: (key) => {
      delete data[key];
    },
  };
}

const broken: StorageLike = {
  getItem: () => {
    throw new Error("denied");
  },
  setItem: () => {
    throw new Error("quota");
  },
  removeItem: () => {
    throw new Error("denied");
  },
};

describe("stored keys", () => {
  it("allows only the known keys", () => {
    expect(isStoredKey("commitsmith.repo")).toBe(true);
    expect(isStoredKey("commitsmith.theme")).toBe(true);
    expect(isStoredKey("commitsmith.token")).toBe(true);
    expect(isStoredKey("commitsmith.other")).toBe(false);
  });
});

describe("loadRaw/saveRaw", () => {
  it("reads what was written", () => {
    const storage = fakeStorage();
    saveRaw("commitsmith.repo", "/tmp/demo", storage);
    expect(storage.data["commitsmith.repo"]).toBe("/tmp/demo");
    expect(loadRaw("commitsmith.repo", storage)).toBe("/tmp/demo");
  });

  it("removes the entry for null", () => {
    const storage = fakeStorage({ "commitsmith.theme": "dark" });
    saveRaw("commitsmith.theme", null, storage);
    expect(loadRaw("commitsmith.theme", storage)).toBeNull();
  });

  it("survives a storage that throws and works without storage", () => {
    expect(loadRaw("commitsmith.theme", broken)).toBeNull();
    expect(() => saveRaw("commitsmith.theme", "light", broken)).not.toThrow();
    expect(loadRaw("commitsmith.repo", null)).toBeNull();
  });
});
