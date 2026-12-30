import { describe, expect, it } from "vitest";
import { layoutGraph } from "./graph";

describe("layoutGraph", () => {
  it("keeps a linear history in one lane", () => {
    const layout = layoutGraph([
      { id: "c", parents: ["b"] },
      { id: "b", parents: ["a"] },
      { id: "a", parents: [] },
    ]);
    expect(layout.lanes).toBe(1);
    expect(layout.rows.map((row) => row.lane)).toEqual([0, 0, 0]);
    expect(layout.rows[0].incoming).toEqual([]);
    expect(layout.rows[1].incoming).toEqual([0]);
    expect(layout.rows[1].outgoing).toEqual([0]);
    expect(layout.rows[2].outgoing).toEqual([]);
  });

  it("opens a lane for a second parent and merges it back", () => {
    const layout = layoutGraph([
      { id: "m", parents: ["a", "b"] },
      { id: "a", parents: ["base"] },
      { id: "b", parents: ["base"] },
      { id: "base", parents: [] },
    ]);
    expect(layout.lanes).toBe(2);
    expect(layout.rows[0].outgoing).toEqual([0, 1]);
    expect(layout.rows[1].outgoing).toEqual([0]);
    expect(layout.rows[2].lane).toBe(1);
    expect(layout.rows[2].passing).toEqual([0]);
    expect(layout.rows[3].incoming).toEqual([0, 1]);
    expect(layout.rows[3].lane).toBe(0);
  });

  it("gives an unrelated tip its own lane", () => {
    const layout = layoutGraph([
      { id: "main", parents: ["base"] },
      { id: "other", parents: ["base"] },
      { id: "base", parents: [] },
    ]);
    expect(layout.rows[0].lane).toBe(0);
    expect(layout.rows[1].lane).toBe(1);
    expect(layout.rows[1].passing).toEqual([0]);
    expect(layout.rows[2].incoming).toEqual([0, 1]);
  });
});
