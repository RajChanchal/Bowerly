import { create } from "zustand";
import type { KindFilter, SortKey, WhenFilter } from "./filter";

/** Where the files come from: one folder, or a list Bowerly keeps. */
export type ShowcaseSource = "folder" | "sorted" | "pinned" | "recent";
export const SOURCES: readonly ShowcaseSource[] = ["folder", "sorted", "pinned", "recent"];
export type ViewMode = "grid" | "list";

/** Tile edge in CSS px: the size slider's range. */
export const TILE_MIN = 120;
export const TILE_MAX = 280;

interface ShowcaseState {
  source: ShowcaseSource;
  view: ViewMode;
  folder: string | null;
  includeSubfolders: boolean;
  query: string;
  kind: KindFilter;
  sort: SortKey;
  tile: number;
  /** Selected files, by absolute path. */
  selected: ReadonlySet<string>;
  /** Last file clicked without Shift: where a Shift-click range starts. */
  anchor: string | null;
  /** Show only photos of this person. */
  person: number | null;
  /** Sorted by Bowerly: category, sort (batch) and date filters. */
  category: string | null;
  batch: string | null;
  when: WhenFilter;
  setSource: (s: ShowcaseSource) => void;
  setView: (v: ViewMode) => void;
  /** Opens a folder (e.g. right after a sort). */
  showFolder: (folder: string, includeSubfolders?: boolean) => void;
  setCategory: (c: string | null) => void;
  setBatch: (b: string | null) => void;
  setWhen: (w: WhenFilter) => void;
  setPerson: (id: number | null) => void;
  setFolder: (folder: string | null) => void;
  setIncludeSubfolders: (v: boolean) => void;
  setQuery: (q: string) => void;
  setKind: (k: KindFilter) => void;
  setSort: (s: SortKey) => void;
  setTile: (n: number) => void;
  setSelected: (s: ReadonlySet<string>, anchor?: string | null) => void;
  toggle: (path: string) => void;
  clearSelection: () => void;
}

const EMPTY: ReadonlySet<string> = new Set();

export const useShowcase = create<ShowcaseState>((set, get) => ({
  source: "folder",
  view: "grid",
  folder: null,
  includeSubfolders: true,
  query: "",
  kind: "all",
  sort: "newest",
  tile: 180,
  selected: EMPTY,
  anchor: null,
  person: null,
  category: null,
  batch: null,
  when: "any",
  setSource: (source) => set({ source, selected: EMPTY, anchor: null, person: null, query: "", category: null, batch: null }),
  setView: (view) => set({ view }),
  showFolder: (folder, includeSubfolders = true) =>
    set({ source: "folder", folder, includeSubfolders, selected: EMPTY, anchor: null, query: "", person: null }),
  setCategory: (category) => set({ category }),
  setBatch: (batch) => set({ batch }),
  setWhen: (when) => set({ when }),
  setPerson: (person) => set({ person }),
  setFolder: (folder) => set({ folder, selected: EMPTY, anchor: null, query: "", person: null }),
  setIncludeSubfolders: (includeSubfolders) => set({ includeSubfolders, selected: EMPTY, anchor: null }),
  setQuery: (query) => set({ query }),
  setKind: (kind) => set({ kind }),
  setSort: (sort) => set({ sort }),
  setTile: (tile) => set({ tile: Math.min(TILE_MAX, Math.max(TILE_MIN, tile)) }),
  setSelected: (selected, anchor) => set(anchor === undefined ? { selected } : { selected, anchor }),
  toggle: (path) => {
    const next = new Set(get().selected);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    set({ selected: next, anchor: path });
  },
  clearSelection: () => set({ selected: EMPTY, anchor: null }),
}));
