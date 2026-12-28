// Pure draft model of the settings page: holds the loaded values, the edits
// and builds the minimal patch (only changed fields) for POST /api/settings.
// Nothing here touches the DOM or the API, so the rules are unit-tested.

import type { SettingsField, SettingsValues } from "../../api";

export interface SettingsDraft {
  /** Values as loaded from the server, for the change comparison. */
  base: SettingsValues;
  /** Current (edited) values; numbers stay typed values while they parse. */
  values: SettingsValues;
  /** Raw text of edited fields, so an invalid number is not swallowed. */
  texts: Partial<Record<SettingsField, string>>;
}

export interface DraftProblem {
  field: SettingsField;
  message: string;
}

export interface PatchResult {
  patch: Partial<SettingsValues>;
  problems: DraftProblem[];
}

/** All number inputs of the settings page. */
export type NumberField = "max_subject" | "recommended_subject" | "history_depth";

export const NUMBER_FIELDS: readonly NumberField[] = [
  "max_subject",
  "recommended_subject",
  "history_depth",
];

function cloneValues(values: SettingsValues): SettingsValues {
  return { ...values, scopes: [...values.scopes] };
}

export function newDraft(values: SettingsValues): SettingsDraft {
  return {
    base: cloneValues(values),
    values: cloneValues(values),
    texts: {},
  };
}

/** A whole, non-negative number — the core types reject anything else. */
export function parseCount(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) {
    return null;
  }
  const value = Number.parseInt(trimmed, 10);
  return Number.isSafeInteger(value) ? value : null;
}

/** Scopes are edited as one per line, commas are accepted as separators. */
export function parseScopes(raw: string): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const part of raw.split(/[\n,]/)) {
    const scope = part.trim();
    if (scope && !seen.has(scope)) {
      seen.add(scope);
      result.push(scope);
    }
  }
  return result;
}

function sameScopes(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((value, index) => value === b[index]);
}

/** What a field's control shows, including an unparsed number raw text. */
export function draftText(draft: SettingsDraft, field: SettingsField): string {
  const edited = draft.texts[field];
  if (edited !== undefined) {
    return edited;
  }
  const value = draft.values[field];
  if (Array.isArray(value)) {
    return value.join("\n");
  }
  return String(value);
}

export function setDraftText(draft: SettingsDraft, field: SettingsField, raw: string): void {
  draft.texts[field] = raw;
  switch (field) {
    case "scopes":
      draft.values.scopes = parseScopes(raw);
      return;
    case "max_subject":
    case "recommended_subject":
    case "history_depth": {
      const parsed = parseCount(raw);
      if (parsed !== null) {
        draft.values[field] = parsed;
      }
      return;
    }
    case "emoji":
    case "co_author":
      return;
    default:
      draft.values[field] = raw;
  }
}

export function setDraftBool(draft: SettingsDraft, field: "emoji" | "co_author", value: boolean): void {
  draft.values[field] = value;
}

function copyIfChanged<K extends SettingsField>(
  patch: Partial<SettingsValues>,
  field: K,
  base: SettingsValues,
  values: SettingsValues,
): void {
  if (values[field] !== base[field]) {
    patch[field] = values[field];
  }
}

/**
 * The patch for POST /api/settings: only fields whose value differs from the
 * loaded one. A number field with unparseable text yields a problem naming
 * the field and is left out of the patch.
 */
export function buildPatch(draft: SettingsDraft): PatchResult {
  const { base, values, texts } = draft;
  const patch: Partial<SettingsValues> = {};
  const problems: DraftProblem[] = [];

  for (const field of NUMBER_FIELDS) {
    const raw = texts[field];
    if (raw !== undefined) {
      const parsed = parseCount(raw);
      if (parsed === null) {
        problems.push({ field, message: `${field}: ganze Zahl erwartet` });
        continue;
      }
      values[field] = parsed;
    }
    copyIfChanged(patch, field, base, values);
  }

  if (!sameScopes(values.scopes, base.scopes)) {
    patch.scopes = [...values.scopes];
  }
  copyIfChanged(patch, "author", base, values);
  copyIfChanged(patch, "user", base, values);
  copyIfChanged(patch, "prefix", base, values);
  copyIfChanged(patch, "profile", base, values);
  copyIfChanged(patch, "ticket_prefix", base, values);
  copyIfChanged(patch, "reference", base, values);
  copyIfChanged(patch, "branch_template", base, values);
  copyIfChanged(patch, "emoji", base, values);
  copyIfChanged(patch, "co_author", base, values);
  copyIfChanged(patch, "co_author_name", base, values);
  copyIfChanged(patch, "release_tag_prefix", base, values);
  copyIfChanged(patch, "release_base_branch", base, values);

  return { patch, problems };
}

/** True when a save would send something or would report a local problem. */
export function hasEdits(draft: SettingsDraft): boolean {
  const { patch, problems } = buildPatch(draft);
  return problems.length > 0 || Object.keys(patch).length > 0;
}
