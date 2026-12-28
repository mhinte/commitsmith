// Theme choice: system default, explicit light or dark; the resolved theme is
// written to <html data-theme="…"> and the CSS tokens follow it.

import { loadRaw, saveRaw, type StorageLike } from "./persist";

export type ThemeMode = "system" | "light" | "dark";
export type Theme = "light" | "dark";

/** The only thing the theme needs from the root element (testable without a DOM). */
export interface ThemeRoot {
  setAttribute(name: string, value: string): void;
}

const THEME_KEY = "commitsmith.theme" as const;

export function isThemeMode(value: string | null): value is ThemeMode {
  return value === "system" || value === "light" || value === "dark";
}

/** The browser chrome colour that belongs to a resolved theme. */
export function themeColor(theme: Theme): string {
  return theme === "dark" ? "#11131a" : "#f4f5f9";
}

/** What a mode means right now: system follows the OS setting. */
export function resolveTheme(mode: ThemeMode, systemPrefersDark: boolean): Theme {
  if (mode === "system") {
    return systemPrefersDark ? "dark" : "light";
  }
  return mode;
}

export function readThemeMode(storage?: StorageLike | null): ThemeMode {
  const raw = loadRaw(THEME_KEY, storage);
  return isThemeMode(raw) ? raw : "system";
}

export function writeThemeMode(mode: ThemeMode, storage?: StorageLike | null): void {
  saveRaw(THEME_KEY, mode, storage);
}

export function systemPrefersDark(): boolean {
  return typeof matchMedia !== "undefined" && matchMedia("(prefers-color-scheme: dark)").matches;
}

/** Writes the resolved theme onto the root element and returns it. */
export function applyTheme(
  mode: ThemeMode = readThemeMode(),
  root: ThemeRoot | null = typeof document !== "undefined" ? document.documentElement : null,
  prefersDark: boolean = systemPrefersDark(),
): Theme {
  const theme = resolveTheme(mode, prefersDark);
  root?.setAttribute("data-theme", theme);
  return theme;
}

/** Follows OS light/dark changes; a no-op where matchMedia does not exist. */
export function watchSystemTheme(onChange: () => void): void {
  if (typeof matchMedia === "undefined") {
    return;
  }
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", onChange);
}

/** Keeps the browser chrome in step with the page. */
export function applyThemeColor(theme: Theme): void {
  if (typeof document === "undefined") {
    return;
  }
  document.querySelector('meta[name="theme-color"]')?.setAttribute("content", themeColor(theme));
}
