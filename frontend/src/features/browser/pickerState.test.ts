import { describe, expect, it } from "vitest";
import type { BrowseDto } from "../../api";
import { beginBrowse, openedPicker, settleBrowse } from "./pickerState";

const listing = (path: string): BrowseDto => ({
  path,
  parent: null,
  repo: false,
  roots: [path],
  entries: [],
});

describe("picker state", () => {
  it("starts empty and loading", () => {
    expect(openedPicker()).toStrictEqual({ data: null, error: null, loading: true, input: "", seq: 0 });
  });

  it("keeps the previous listing visible while the next one loads", () => {
    const first = settleBrowse(beginBrowse(openedPicker(), null), 1, { data: listing("/one") });
    const next = beginBrowse(first, "/two");
    expect(next.data?.path).toBe("/one");
    expect(next.loading).toBe(true);
    expect(next.input).toBe("/two");
    expect(next.seq).toBe(2);
  });

  it("takes the typed path into the field after a successful listing", () => {
    const started = beginBrowse(openedPicker(), "/two");
    const done = settleBrowse(started, started.seq, { data: listing("/two") });
    expect(done.input).toBe("/two");
    expect(done.loading).toBe(false);
  });

  it("keeps the typed path and the old listing when a jump fails", () => {
    const first = settleBrowse(beginBrowse(openedPicker(), null), 1, { data: listing("/one") });
    const started = beginBrowse(first, "/etc");
    const failed = settleBrowse(started, started.seq, { error: "outside the browse roots" });
    expect(failed.error).toBe("outside the browse roots");
    expect(failed.input).toBe("/etc");
    expect(failed.data?.path).toBe("/one");
    expect(failed.loading).toBe(false);
  });

  it("drops an answer for an older request", () => {
    const first = beginBrowse(openedPicker(), "/a");
    const second = beginBrowse(first, "/b");
    const late = settleBrowse(second, first.seq, { data: listing("/a") });
    expect(late).toBe(second);
    expect(late.input).toBe("/b");
  });

  it("ignores an answer from a dialog that was closed and reopened", () => {
    // The counter is monotonic across opens: the reopened dialog starts at a
    // higher sequence than any request the previous dialog had in flight.
    const oldRequest = beginBrowse(openedPicker(1), null);
    expect(oldRequest.seq).toBe(2);
    const reopened = beginBrowse(openedPicker(oldRequest.seq + 1), null);
    expect(reopened.seq).toBe(oldRequest.seq + 2);
    const stale = settleBrowse(reopened, oldRequest.seq, { data: listing("/old") });
    expect(stale).toBe(reopened);
    expect(stale.loading).toBe(true);
    expect(stale.data).toBeNull();
  });
});
