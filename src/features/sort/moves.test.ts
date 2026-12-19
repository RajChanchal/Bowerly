import { beforeEach, describe, expect, it } from "vitest";
import type { MoveSnapshot } from "@/lib/api";
import { useMoves } from "./moves";

const snap = (jobId: string, state: MoveSnapshot["state"], done: number): MoveSnapshot => ({
  jobId,
  analysisJobId: "a1",
  folder: "/x",
  state,
  error: null,
  progress: { done, total: 2, moved: done, failed: 0, current: null },
  failures: [],
  unchanged: 0,
  kept: 0,
  blocked: 0,
  foldersCreated: 0,
  byCategory: {},
  inHistory: true,
});

describe("useMoves", () => {
  beforeEach(() => useMoves.setState({ snap: null, dismissed: new Set() }));

  it("keeps the finished event when the start call returns after it", () => {
    const s = useMoves.getState();
    s.adopt(snap("b2", "running", 1));
    s.adopt(snap("b2", "completed", 2));
    s.adopt(snap("b2", "running", 0)); // late reply of start_moves
    expect(useMoves.getState().snap?.state).toBe("completed");
  });

  it("switches to a new job after an earlier one finished", () => {
    const s = useMoves.getState();
    s.adopt(snap("b1", "completed", 2));
    s.adopt(snap("b2", "running", 0));
    expect(useMoves.getState().snap?.jobId).toBe("b2");
  });

  it("drops late events of a dismissed job", () => {
    const s = useMoves.getState();
    s.adopt(snap("b1", "running", 1));
    s.set(null);
    useMoves.getState().adopt(snap("b1", "completed", 2));
    expect(useMoves.getState().snap).toBeNull();
  });
});
