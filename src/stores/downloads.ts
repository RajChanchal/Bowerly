import { create } from "zustand";
import { setupApi, type DownloadProgress } from "@/lib/api";

interface DownloadsState {
  byModel: Record<string, DownloadProgress>;
  set: (p: DownloadProgress) => void;
  clear: (modelId: string) => void;
}

export const useDownloads = create<DownloadsState>((set) => ({
  byModel: {},
  set: (p) => set((s) => ({ byModel: { ...s.byModel, [p.modelId]: p } })),
  clear: (modelId) =>
    set((s) => {
      const next = { ...s.byModel };
      delete next[modelId];
      return { byModel: next };
    }),
}));

/** Call once at app start: mirrors backend download events into the store. */
export function subscribeDownloads() {
  return setupApi.onDownloadProgress((p) => useDownloads.getState().set(p));
}
