// Theme choice: system default, explicit light or dark; the resolved theme is
// written to <html data-theme="…"> and the CSS tokens follow it.

import { loadRaw, saveRaw } from "./persist";

export type ThemeMode = "system" | "light" | "dark";
export type Theme = "light" | "dark";

const THEME_KEY = "commitsmith.theme" as const;

export function isThemeMode(value: string | null): value is ThemeMode {
  return value === "system" || value === "light" || value === "dark";
}

/** What a mode means right now: system follows the OS setting. */
export function resolveTheme(mode: ThemeMode, systemPrefersDark: boolean): Theme {
  if (mode === "system") {
    return systemPrefersDark ? "dark" : "light";
  }
  return mode;
}

export function readThemeMode(): ThemeMode {
  const raw = loadRaw(THEME_KEY);
  return isThemeMode(raw) ? raw : "system";
}

export function writeThemeMode(mode: ThemeMode): void {
  saveRaw(THEME_KEY, mode);
}

export function systemPrefersDark(): boolean {
  return typeof matchMedia !== "undefined" && matchMedia("(prefers-color-scheme: dark)").matches;
}

/** Writes the resolved theme onto the root element and returns it. */
export function applyTheme(
  mode: ThemeMode = readThemeMode(),
  root: HTMLElement | null = typeof document !== "undefined" ? document.documentElement : null,
): Theme {
  const theme = resolveTheme(mode, systemPrefersDark());
  root?.setAttribute("data-theme", theme);
  return theme;
}
