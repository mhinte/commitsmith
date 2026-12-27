import { describe, expect, it } from "vitest";
import { menuIndex } from "./menu";

describe("menuIndex", () => {
  it("wraps forward and backward", () => {
    expect(menuIndex(0, 1, 3)).toBe(1);
    expect(menuIndex(2, 1, 3)).toBe(0);
    expect(menuIndex(0, -1, 3)).toBe(2);
  });

  it("answers -1 for an empty menu", () => {
    expect(menuIndex(0, 1, 0)).toBe(-1);
  });
});
