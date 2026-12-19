import { beforeEach, describe, expect, it } from "vitest";
import type { AnalysisEvent, AnalysisSnapshot, AnalyzedFile } from "@/lib/api";
import { countByCategory, estimateSecondsLeft, finalCategory, reduceEvents, useAnalysis } from "./analysis";

const snap = (over: Partial<AnalysisSnapshot> = {}): AnalysisSnapshot => ({
  jobId: "j1",
  folder: "/x",
  includeSubfolders: false,
  state: "scanning",
  error: null,
  total: 0,
  items: [],
  skipped: [],
  skippedCounts: {},
  current: null,
  modelId: null,
  useAi: true,
  ...over,
});

const item = (id: number, category = "photos"): AnalyzedFile => ({
  id,
  path: `/x/${id}`,
  relPath: String(id),
  name: String(id),
  ext: "jpg",
  kind: "image",
  size: 1,
  hash: String(id),
  method: "vision",
  aiCategory: category,
  confidence: 0.9,
  category,
  reviewReason: null,
  cached: false,
  likelyScreenshot: false,
  elapsedMs: 1,
});

const ev = {
  item: (id: number, category?: string, jobId = "j1"): AnalysisEvent => ({ type: "item", jobId, item: item(id, category) }),
  state: (state: AnalysisSnapshot["state"], jobId = "j1"): AnalysisEvent => ({ type: "state", jobId, state, error: null }),
};

describe("reduceEvents", () => {
  it("keeps items in scan order even when they finish out of order", () => {
    const s = reduceEvents(snap(), [ev.item(2), ev.item(0), ev.item(1)]);
    expect(s.items.map((i) => i.id)).toEqual([0, 1, 2]);
  });

  it("is idempotent for re-delivered items", () => {
    const s = reduceEvents(snap(), [ev.item(0), ev.item(1), ev.item(0, "contracts")]);
    expect(s.items.map((i) => [i.id, i.category])).toEqual([
      [0, "contracts"],
      [1, "photos"],
    ]);
  });

  it("ignores other jobs' events", () => {
    const s = snap();
    expect(reduceEvents(s, [ev.item(0, "photos", "other")])).toBe(s);
  });

  it("treats terminal states as final and clears the current file", () => {
    let s = reduceEvents(snap({ current: { id: 0, name: "a", relPath: "a", kind: "image", thumb: null } }), [ev.state("cancelled")]);
    expect(s.current).toBeNull();
    s = reduceEvents(s, [ev.state("running")]);
    expect(s.state).toBe("cancelled");
  });

  it("counts late skips", () => {
    const s = reduceEvents(snap({ skippedCounts: { hidden: 2 } }), [
      { type: "skip", jobId: "j1", skipped: { relPath: "a", reason: "hidden", isDir: false } },
    ]);
    expect(s.skippedCounts.hidden).toBe(3);
    expect(s.skipped).toHaveLength(1);
  });
});

describe("store", () => {
  beforeEach(() => useAnalysis.getState().reset());

  it("replays events that raced ahead of the start command's reply", () => {
    const st = useAnalysis.getState();
    st.applyEvents([{ type: "scanned", jobId: "j1", total: 2, skipped: [], skippedCounts: {} }, ev.state("running"), ev.item(0)]);
    expect(useAnalysis.getState().snap).toBeNull();
    st.setSnapshot(snap());
    const s = useAnalysis.getState().snap!;
    expect(s.total).toBe(2);
    expect(s.state).toBe("running");
    expect(s.items).toHaveLength(1);
    expect(useAnalysis.getState().early).toEqual([]);
  });

  it("records overrides and drops them when set back to the proposal", () => {
    const st = useAnalysis.getState();
    st.setSnapshot(snap({ items: [item(0, "photos")] }));
    st.setOverride(0, "screenshots_junk", "photos");
    expect(finalCategory(item(0, "photos"), useAnalysis.getState().overrides)).toBe("screenshots_junk");
    st.setOverride(0, "photos", "photos");
    expect(useAnalysis.getState().overrides).toEqual({});
  });

  it("samples progress only while running", () => {
    const st = useAnalysis.getState();
    st.setSnapshot(snap({ state: "running" }));
    st.applyEvents([ev.item(0)]);
    st.applyEvents([ev.item(1)]);
    expect(useAnalysis.getState().samples).toHaveLength(2);
    st.applyEvents([ev.state("paused")]);
    expect(useAnalysis.getState().samples).toEqual([]);
  });
});

describe("helpers", () => {
  it("counts by final category", () => {
    const items = [item(0, "photos"), item(1, "photos"), item(2, "needs_review")];
    expect(Object.fromEntries(countByCategory(items, { 1: "contracts" }))).toEqual({ photos: 1, contracts: 1, needs_review: 1 });
  });

  it("estimates time left from the observed rate", () => {
    const samples = [0, 1, 2, 3].map((i) => ({ t: i * 1000, done: i * 2 }));
    expect(estimateSecondsLeft(samples, 16)).toBe(5); // 2 files/s, 10 left
    expect(estimateSecondsLeft(samples.slice(0, 2), 16)).toBeNull();
  });
});
