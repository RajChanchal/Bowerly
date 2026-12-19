import { create } from "zustand";
import { showcaseApi, type TransferSnapshot } from "@/lib/api";

export const transferFinished = (s: TransferSnapshot) => s.state !== "running";

const PHASE = { checking: 0, working: 1 } as const;

interface TransferStore {
  snap: TransferSnapshot | null;
  dismiss: () => void;
  /** Same rule as sorting's moves: never go back to an older snapshot of the same job. */
  adopt: (s: TransferSnapshot) => void;
  dismissed: ReadonlySet<string>;
}

export const useTransfer = create<TransferStore>((set, get) => ({
  snap: null,
  dismissed: new Set(),
  dismiss: () => {
    const cur = get().snap;
    if (cur) set({ snap: null, dismissed: new Set(get().dismissed).add(cur.jobId) });
  },
  adopt: (s) => {
    const { snap: cur, dismissed } = get();
    if (dismissed.has(s.jobId)) return;
    if (!cur || cur.jobId !== s.jobId) return set({ snap: s });
    if (transferFinished(cur)) return;
    if (transferFinished(s)) return set({ snap: s });
    const step = PHASE[s.phase] - PHASE[cur.phase];
    if (step > 0 || (step === 0 && s.progress.done >= cur.progress.done)) set({ snap: s });
  },
}));

export async function subscribeTransfer() {
  const off = await showcaseApi.onTransfer((s) => useTransfer.getState().adopt(s));
  const existing = await showcaseApi.get();
  if (existing && !useTransfer.getState().snap) useTransfer.getState().adopt(existing);
  return off;
}
