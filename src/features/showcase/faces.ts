import { create } from "zustand";
import { facesApi, type FaceSnapshot } from "@/lib/api";

export const faceJobFinished = (s: FaceSnapshot) => s.state !== "running";

interface FaceJobStore {
  snap: FaceSnapshot | null;
  /** Never goes back to an older snapshot of the same job (events can overtake replies). */
  adopt: (s: FaceSnapshot) => void;
}

export const useFaceJob = create<FaceJobStore>((set, get) => ({
  snap: null,
  adopt: (s) => {
    const cur = get().snap;
    if (!cur || cur.jobId !== s.jobId) return set({ snap: s });
    if (faceJobFinished(cur)) return;
    if (faceJobFinished(s) || s.done >= cur.done) set({ snap: s });
  },
}));

export async function subscribeFaces() {
  const off = await facesApi.onEvent((s) => useFaceJob.getState().adopt(s));
  const existing = await facesApi.get();
  if (existing && !useFaceJob.getState().snap) useFaceJob.getState().adopt(existing);
  return off;
}

/**
 * Number for each unnamed person ("Person 3"), in the order they were first
 * found, so it doesn't change when the list re-sorts by photo count.
 */
export function personNumbers(people: readonly { id: number }[]): Map<number, number> {
  return new Map([...people].map((p) => p.id).sort((a, b) => a - b).map((id, i) => [id, i]));
}
