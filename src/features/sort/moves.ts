import { create } from "zustand";
import { moveApi, type MoveSnapshot } from "@/lib/api";

interface MoveStore {
  snap: MoveSnapshot | null;
  /** Job ids the user dismissed: their late events are dropped. */
  dismissed: ReadonlySet<string>;
  set: (s: MoveSnapshot | null) => void;
  /**
   * Take a snapshot without going back in time: events for a job can arrive
   * before the call that started it returns, so an older snapshot of the job
   * already shown never replaces a newer one.
   */
  adopt: (s: MoveSnapshot) => void;
}

export const moveFinished = (s: MoveSnapshot) => s.state !== "running";

const isNewer = (next: MoveSnapshot, cur: MoveSnapshot) => {
  if (moveFinished(cur)) return false;
  return moveFinished(next) || next.progress.done >= cur.progress.done;
};

/** The current (or last finished) move job, mirrored from the backend. */
export const useMoves = create<MoveStore>((set, get) => ({
  snap: null,
  dismissed: new Set(),
  set: (snap) => {
    const cur = get().snap;
    if (!snap && cur) set({ snap: null, dismissed: new Set(get().dismissed).add(cur.jobId) });
    else set({ snap });
  },
  adopt: (s) => {
    const { snap: cur, dismissed } = get();
    if (dismissed.has(s.jobId)) return;
    if (!cur || cur.jobId !== s.jobId || isNewer(s, cur)) set({ snap: s });
  },
}));

/**
 * Call once at app start. Snapshots are small (counts, not files), so each
 * event simply replaces the stored one.
 */
export async function subscribeMoves() {
  const off = await moveApi.onEvent((s) => useMoves.getState().adopt(s));
  const existing = await moveApi.get();
  if (existing && !useMoves.getState().snap) useMoves.getState().adopt(existing);
  return off;
}
