import { create } from "zustand";
import {
  sortApi,
  NEEDS_REVIEW,
  type AnalysisEvent,
  type AnalysisSnapshot,
  type AnalyzedFile,
  type JobState,
} from "@/lib/api";

export interface ProgressSample {
  t: number;
  done: number;
}

interface AnalysisStore {
  snap: AnalysisSnapshot | null;
  /** User's category changes in the review table: file id → category id. */
  overrides: Record<number, string>;
  /** Events that arrived before `start_analysis` returned the snapshot. */
  early: AnalysisEvent[];
  /** (time ms, files done) while running, for the ETA. Reset on pause. */
  samples: ProgressSample[];
  setSnapshot: (s: AnalysisSnapshot | null) => void;
  applyEvents: (events: AnalysisEvent[]) => void;
  setOverride: (id: number, category: string, original: string) => void;
  reset: () => void;
}

export const useAnalysis = create<AnalysisStore>((set) => ({
  snap: null,
  overrides: {},
  early: [],
  samples: [],
  setSnapshot: (snap) =>
    set((s) => {
      const base = snap && { ...snap, items: [...snap.items].sort((a, b) => a.id - b.id) };
      // Replay events for this job that raced ahead of the command's reply.
      return { snap: base && reduceEvents(base, s.early), overrides: {}, early: [], samples: [] };
    }),
  applyEvents: (events) =>
    set((s) => {
      if (s.snap) {
        const other = events.filter((e) => e.jobId !== s.snap!.jobId);
        const snap = reduceEvents(s.snap, events);
        const samples =
          snap.state !== "running"
            ? [] // a pause shouldn't count as slow progress
            : snap.items.length !== s.snap.items.length
              ? [...s.samples, { t: Date.now(), done: snap.items.length }].slice(-30)
              : s.samples;
        return { snap, samples, early: other.length ? [...s.early, ...other].slice(-500) : s.early };
      }
      return { early: [...s.early, ...events].slice(-500) };
    }),
  setOverride: (id, category, original) =>
    set((s) => {
      const overrides = { ...s.overrides };
      if (category === original) delete overrides[id];
      else overrides[id] = category;
      return { overrides };
    }),
  reset: () => set({ snap: null, overrides: {}, early: [], samples: [] }),
}));

/** Pure: folds a batch of backend events into a snapshot (events for other jobs are ignored). */
export function reduceEvents(snap: AnalysisSnapshot, events: AnalysisEvent[]): AnalysisSnapshot {
  const mine = events.filter((e) => e.jobId === snap.jobId);
  if (!mine.length) return snap;
  const next: AnalysisSnapshot = { ...snap };
  const newItems: AnalyzedFile[] = [];
  for (const e of mine) {
    switch (e.type) {
      case "state":
        if (isFinished(next.state)) break; // terminal states are final (mirrors Rust)
        next.state = e.state;
        next.error = e.error;
        if (isFinished(e.state)) next.current = null;
        break;
      case "scanned":
        next.total = e.total;
        next.skipped = e.skipped;
        next.skippedCounts = e.skippedCounts;
        break;
      case "current":
        next.current = e.file;
        break;
      case "item":
        newItems.push(e.item);
        break;
      case "skip":
        next.skipped = [...next.skipped, e.skipped];
        next.skippedCounts = { ...next.skippedCounts, [e.skipped.reason]: (next.skippedCounts[e.skipped.reason] ?? 0) + 1 };
        break;
    }
  }
  if (newItems.length) {
    // Idempotent: a re-delivered event replaces, never duplicates, a file.
    const byId = new Map(snap.items.map((it) => [it.id, it]));
    for (const it of newItems) byId.set(it.id, it);
    // Items finish out of order (concurrency); keep scan order for display.
    next.items = [...byId.values()].sort((a, b) => a.id - b.id);
  }
  return next;
}

/** Seconds left from the recent rate, or null until there's enough signal. */
export function estimateSecondsLeft(samples: ProgressSample[], total: number): number | null {
  if (samples.length < 4) return null;
  const first = samples[0]!;
  const last = samples[samples.length - 1]!;
  const rate = (last.done - first.done) / ((last.t - first.t) / 1000);
  return rate > 0 ? (total - last.done) / rate : null;
}

export const isFinished = (s: JobState) => s === "completed" || s === "cancelled" || s === "failed";
export const isActive = (s: JobState) => !isFinished(s);

/** The category a file will go to: the user's override, else the proposal. */
export const finalCategory = (item: AnalyzedFile, overrides: Record<number, string>) =>
  overrides[item.id] ?? item.category;

export function countByCategory(items: AnalyzedFile[], overrides: Record<number, string> = {}) {
  const counts = new Map<string, number>();
  for (const it of items) {
    const c = finalCategory(it, overrides);
    counts.set(c, (counts.get(c) ?? 0) + 1);
  }
  return counts;
}

export const needsReview = (item: AnalyzedFile, overrides: Record<number, string>) =>
  finalCategory(item, overrides) === NEEDS_REVIEW;

/**
 * Call once at app start: mirrors backend analysis events into the store,
 * batched per animation-ish frame so 10k-file runs don't re-render per file.
 */
export async function subscribeAnalysis() {
  let queue: AnalysisEvent[] = [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    timer = undefined;
    const batch = queue;
    queue = [];
    useAnalysis.getState().applyEvents(batch);
  };
  const off = await sortApi.onEvent((e) => {
    queue.push(e);
    // State changes feel instant; progress is fine at ~8 fps.
    if (e.type === "state") {
      clearTimeout(timer);
      flush();
    } else {
      timer ??= setTimeout(flush, 120);
    }
  });
  // Restore a job that kept running while the window reloaded.
  const existing = await sortApi.get();
  if (existing && !useAnalysis.getState().snap) useAnalysis.getState().setSnapshot(existing);
  return () => {
    clearTimeout(timer);
    off();
  };
}
