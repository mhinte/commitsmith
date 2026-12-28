// localStorage access with a key allowlist; callers take validated keys and
// values from their own modules. Storage errors (private mode, quota) are
// swallowed so the app keeps working without remembered values.

export type StorageLike = Pick<Storage, "getItem" | "setItem" | "removeItem">;

export type StoredKey =
  | "commitsmith.repo"
  | "commitsmith.theme"
  | "commitsmith.token"
  | "commitsmith.diff"
  | "commitsmith.autotag";

const KEYS: readonly StoredKey[] = [
  "commitsmith.repo",
  "commitsmith.theme",
  "commitsmith.token",
  "commitsmith.diff",
  "commitsmith.autotag",
];

export function isStoredKey(key: string): key is StoredKey {
  return (KEYS as readonly string[]).includes(key);
}

function browserStorage(): StorageLike | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function loadRaw(
  key: StoredKey,
  storage: StorageLike | null | undefined = browserStorage(),
): string | null {
  if (!storage) {
    return null;
  }
  try {
    return storage.getItem(key);
  } catch {
    return null;
  }
}

export function saveRaw(
  key: StoredKey,
  value: string | null,
  storage: StorageLike | null | undefined = browserStorage(),
): void {
  if (!storage) {
    return;
  }
  try {
    if (value === null) {
      storage.removeItem(key);
    } else {
      storage.setItem(key, value);
    }
  } catch {
    // Private mode or a full quota: the app keeps working without the value.
  }
}
