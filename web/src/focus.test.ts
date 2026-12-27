import { describe, expect, it } from "vitest";
import { chooseCaret } from "./focus";

describe("chooseCaret", () => {
  it("prefers the remembered selection", () => {
    expect(chooseCaret([3, 7], [0, 0])).toStrictEqual([3, 7]);
  });

  it("falls back to the rebuilt element's start", () => {
    expect(chooseCaret(null, [5, 9])).toStrictEqual([5, 5]);
  });

  it("answers null when there is nothing to select", () => {
    expect(chooseCaret(null, null)).toBeNull();
  });
});
