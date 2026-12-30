import { describe, expect, it } from "vitest";
import type { RepoEntryDto } from "../../api";
import { repositoryOptions, selectedRepoValue } from "./repoSelection";

const repo = (path: string, overrides: Partial<RepoEntryDto> = {}): RepoEntryDto => ({
  name: path.split("/").pop() ?? path,
  path,
  branch: "main",
  open: false,
  error: null,
  ...overrides,
});

describe("repositoryOptions", () => {
  it("shows only repository names", () => {
    const options = repositoryOptions(
      [repo("/work/a", { branch: "main", open: true }), repo("/work/b", { branch: "dev" })],
      { name: "a", path: "/work/a" },
    );
    expect(options.map((option) => option.label)).toEqual(["a", "b"]);
  });

  it("does not duplicate the open repository when its path is spelled differently", () => {
    const options = repositoryOptions([repo("/work/a", { name: "project", open: true })], {
      name: "project",
      path: "/canonical/project",
    });
    expect(options).toEqual([
      { value: "/canonical/project", label: "project", disabled: false },
    ]);
  });

  it("adds the open repository when it is absent from the list", () => {
    const options = repositoryOptions([repo("/work/a")], {
      name: "fresh",
      path: "/work/fresh",
    });
    expect(options.map((option) => option.label)).toEqual(["a", "fresh"]);
  });
});

describe("selectedRepoValue", () => {
  it("keeps the open snapshot path even when the last chosen spelling differs", () => {
    const repos = [repo("/work/real", { open: true })];
    expect(selectedRepoValue(repos, "/work/real", "/alias/real/")).toBe("/work/real");
  });

  it("falls back to the first usable repository when the chosen path is stale", () => {
    const repos = [repo("/gone", { error: "missing" }), repo("/work/real")];
    expect(selectedRepoValue(repos, null, "/old")).toBe("/work/real");
  });

  it("prefers a valid chosen path when no repository is open", () => {
    const repos = [repo("/work/a"), repo("/work/b")];
    expect(selectedRepoValue(repos, null, "/work/b")).toBe("/work/b");
  });
});
