// Lanes for the commit graph: pure layout from the parent links of the
// (newest-first) history entries. Each row says where its node sits, which
// lanes from the row above connect into it, which lanes leave it to its
// parents, and which unrelated lanes simply pass through.

export interface GraphEntry {
  id: string;
  parents?: string[];
}

export interface GraphRow {
  /** Lane of this commit's node. */
  lane: number;
  /** Lanes in the row above that point at this commit. */
  incoming: number[];
  /** Lanes that continue from this commit to its parents. */
  outgoing: number[];
  /** Unrelated lanes that run through this row unchanged. */
  passing: number[];
}

export interface GraphLayout {
  rows: GraphRow[];
  /** Number of lanes the widest row needs. */
  lanes: number;
}

export function layoutGraph(entries: GraphEntry[]): GraphLayout {
  const active: (string | null)[] = [];
  const rows: GraphRow[] = [];
  let widest = 1;

  for (const entry of entries) {
    const incoming: number[] = [];
    for (let lane = 0; lane < active.length; lane += 1) {
      if (active[lane] === entry.id) {
        incoming.push(lane);
      }
    }

    let lane = incoming[0];
    if (lane === undefined) {
      lane = active.findIndex((id) => id === null);
      if (lane < 0) {
        lane = active.length;
        active.push(null);
      }
    }

    const passing: number[] = [];
    for (let index = 0; index < active.length; index += 1) {
      const id = active[index];
      if (id !== null && id !== entry.id) {
        passing.push(index);
      }
    }

    for (const index of incoming) {
      active[index] = null;
    }

    const outgoing: number[] = [];
    const spare = incoming.filter((index) => index !== lane);
    const parents = entry.parents ?? [];
    for (let index = 0; index < parents.length; index += 1) {
      let target: number;
      if (index === 0) {
        target = lane;
      } else if (spare.length > 0) {
        target = spare.shift() as number;
      } else {
        target = active.findIndex((id) => id === null);
        if (target < 0) {
          target = active.length;
          active.push(null);
        }
      }
      active[target] = parents[index];
      outgoing.push(target);
    }

    while (active.length > 0 && active[active.length - 1] === null) {
      active.pop();
    }
    widest = Math.max(widest, active.length, lane + 1);

    rows.push({ lane, incoming, outgoing, passing });
  }

  return { rows, lanes: widest };
}
