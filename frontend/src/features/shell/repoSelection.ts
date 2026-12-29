import type { RepoEntryDto } from "../../api";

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
