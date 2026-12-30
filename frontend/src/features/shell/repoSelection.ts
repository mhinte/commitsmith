import type { RepoEntryDto } from "../../api";

export interface RepoOption {
  value: string;
  label: string;
  disabled: boolean;
}

/**
 * Repository selector entries: only the name is shown (the branch sits next
 * to the selector), and the open repository is never listed twice when the
 * config path and the canonical snapshot path differ in spelling.
 */
export function repositoryOptions(
  repos: RepoEntryDto[],
  open: { name: string; path: string } | null,
): RepoOption[] {
  const options: RepoOption[] = [];
  let openPlaced = false;
  for (const repo of repos) {
    const isOpen =
      open !== null && !openPlaced && (repo.path === open.path || repo.name === open.name);
    if (isOpen) {
      openPlaced = true;
    }
    options.push({
      value: isOpen && open !== null ? open.path : repo.path,
      label: repo.name,
      disabled: repo.error !== null,
    });
  }
  if (open && !openPlaced) {
    options.push({ value: open.path, label: open.name, disabled: false });
  }
  return options;
}

/**
 * The value a repository <select> should show. The open snapshot is
 * authoritative: its path is canonical even when the last picker/config path
 * was spelled differently, which used to leave the option list without a
 * matching value.
 */
export function selectedRepoValue(
  repos: RepoEntryDto[],
  openPath: string | null,
  chosen: string | null,
): string {
  if (openPath) {
    return openPath;
  }
  if (chosen && repos.some((repo) => repo.path === chosen)) {
    return chosen;
  }
  return repos.find((repo) => repo.error === null)?.path ?? "";
}
