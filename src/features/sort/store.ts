import { create } from "zustand";

interface SortState {
  folder: string | null;
  includeSubfolders: boolean | null; // null = use the Settings default
  setFolder: (folder: string | null) => void;
  setIncludeSubfolders: (v: boolean) => void;
}

export const useSortStore = create<SortState>((set) => ({
  folder: null,
  includeSubfolders: null,
  setFolder: (folder) => set({ folder }),
  setIncludeSubfolders: (includeSubfolders) => set({ includeSubfolders }),
}));
