import { create } from "zustand";

export const STEPS = ["language", "welcome", "device", "model", "download", "ready"] as const;
export type Step = (typeof STEPS)[number];

interface WizardState {
  index: number;
  direction: 1 | -1;
  modelId: string | null;
  next: () => void;
  back: () => void;
  goTo: (step: Step) => void;
  setModel: (id: string) => void;
}

// Browser-only design preview aid: ?step=model (never used inside Tauri).
const previewIndex = () => {
  if (typeof window === "undefined" || "__TAURI_INTERNALS__" in window) return 0;
  const i = STEPS.indexOf(new URLSearchParams(location.search).get("step") as Step);
  return i < 0 ? 0 : i;
};

export const useWizard = create<WizardState>((set) => ({
  index: previewIndex(),
  direction: 1,
  modelId: null,
  next: () => set((s) => ({ index: Math.min(s.index + 1, STEPS.length - 1), direction: 1 })),
  back: () => set((s) => ({ index: Math.max(s.index - 1, 0), direction: -1 })),
  goTo: (step) => set((s) => ({ index: STEPS.indexOf(step), direction: STEPS.indexOf(step) >= s.index ? 1 : -1 })),
  setModel: (modelId) => set({ modelId }),
}));
