import { describe, expect, it } from "vitest";
import type { StorageLike } from "./persist";
import {
  applyTheme,
  isThemeMode,
  readThemeMode,
  resolveTheme,
  themeColor,
  writeThemeMode,
  type ThemeRoot,
} from "./theme";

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

describe("theme resolution", () => {
  it("follows the system when set to system", () => {
    expect(resolveTheme("system", true)).toBe("dark");
    expect(resolveTheme("system", false)).toBe("light");
  });

  it("keeps an explicit choice regardless of the system", () => {
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });
});

describe("theme mode validation", () => {
  it("accepts the three modes and rejects anything else", () => {
    expect(isThemeMode("system")).toBe(true);
    expect(isThemeMode("dark")).toBe(true);
    expect(isThemeMode("light")).toBe(true);
    expect(isThemeMode("blue")).toBe(false);
    expect(isThemeMode(null)).toBe(false);
  });
});

describe("stored theme mode", () => {
  it("reads a valid stored mode and falls back to system", () => {
    expect(readThemeMode(fakeStorage({ "commitsmith.theme": "dark" }))).toBe("dark");
    expect(readThemeMode(fakeStorage({ "commitsmith.theme": "blue" }))).toBe("system");
    expect(readThemeMode(fakeStorage())).toBe("system");
  });

  it("writes the mode under its key", () => {
    const storage = fakeStorage();
    writeThemeMode("light", storage);
    expect(storage.data["commitsmith.theme"]).toBe("light");
  });
});

describe("theme colour", () => {
  it("names the browser chrome colour per resolved theme", () => {
    expect(themeColor("dark")).toBe("#11131a");
    expect(themeColor("light")).toBe("#f4f5f9");
  });
});

describe("applyTheme", () => {
  it("writes the resolved theme to the root element", () => {
    const attrs: Record<string, string> = {};
    const root: ThemeRoot = {
      setAttribute: (name, value) => {
        attrs[name] = value;
      },
    };
    expect(applyTheme("system", root, true)).toBe("dark");
    expect(attrs["data-theme"]).toBe("dark");
    expect(applyTheme("system", root, false)).toBe("light");
    expect(attrs["data-theme"]).toBe("light");
    expect(applyTheme("dark", root, false)).toBe("dark");
    expect(attrs["data-theme"]).toBe("dark");
  });
});
