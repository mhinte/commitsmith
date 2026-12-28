// Pure draft model of the git identity block: loaded effective values, the
// edits and the minimal patch for POST /api/git-config. Only changed values
// are written; an emptied field is a local problem, not a request.

import type { GitConfigDto, GitConfigPatch } from "../../api";

export type GitIdentityField = "name" | "email";

export interface GitDraft {
  baseName: string;
  baseEmail: string;
  name: string;
  email: string;
}

export interface GitPatchResult {
  patch: GitConfigPatch;
  problems: string[];
}

/** Effective values; an unset identity shows up as an empty field. */
export function newGitDraft(config: GitConfigDto): GitDraft {
  const name = config.name ?? "";
  const email = config.email ?? "";
  return { baseName: name, baseEmail: email, name, email };
}

export function gitDraftText(draft: GitDraft, field: GitIdentityField): string {
  return field === "name" ? draft.name : draft.email;
}

export function setGitDraftText(
  draft: GitDraft,
  field: GitIdentityField,
  value: string,
): void {
  if (field === "name") {
    draft.name = value;
  } else {
    draft.email = value;
  }
}

export function gitDraftDirty(draft: GitDraft): boolean {
  return draft.name !== draft.baseName || draft.email !== draft.baseEmail;
}

/**
 * The patch for POST /api/git-config: only keys whose trimmed value differs
 * from the loaded one. Whitespace-only values are reported locally because
 * the server rejects them as well.
 */
export function buildGitPatch(draft: GitDraft): GitPatchResult {
  const patch: GitConfigPatch = {};
  const problems: string[] = [];
  const pairs: [GitIdentityField, string, string][] = [
    ["name", draft.name, draft.baseName],
    ["email", draft.email, draft.baseEmail],
  ];
  for (const [field, raw, base] of pairs) {
    const value = raw.trim();
    if (value === base) {
      continue;
    }
    if (value === "") {
      problems.push(`user.${field}: darf nicht leer sein`);
      continue;
    }
    patch[field] = value;
  }
  return { patch, problems };
}
