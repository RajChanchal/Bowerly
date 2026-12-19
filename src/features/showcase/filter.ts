import type { FileKind, ListedFile } from "@/lib/api";

export type KindFilter = "all" | "images" | "videos" | "documents" | "other";
export type SortKey = "name" | "newest" | "oldest" | "largest";

export const KIND_FILTERS: readonly KindFilter[] = ["all", "images", "videos", "documents", "other"];
export const SORT_KEYS: readonly SortKey[] = ["newest", "oldest", "name", "largest"];

export type WhenFilter = "any" | "today" | "week" | "month" | "year";
export const WHEN_FILTERS: readonly WhenFilter[] = ["any", "today", "week", "month", "year"];

/** Start of the period, in ms (null: any time). Local midnight for "today". */
export function sinceFor(when: WhenFilter, now = new Date()): number | null {
  const day = 86_400_000;
  switch (when) {
    case "any":
      return null;
    case "today":
      return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    case "week":
      return now.getTime() - 7 * day;
    case "month":
      return now.getTime() - 30 * day;
    case "year":
      return now.getTime() - 365 * day;
  }
}

const DOCS: ReadonlySet<FileKind> = new Set(["pdf", "document", "spreadsheet", "presentation"]);

export function matchesKind(kind: FileKind, f: KindFilter): boolean {
  switch (f) {
    case "all":
      return true;
    case "images":
      return kind === "image";
    case "videos":
      return kind === "video";
    case "documents":
      return DOCS.has(kind);
    case "other":
      return kind !== "image" && kind !== "video" && !DOCS.has(kind);
  }
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** Files to show, in order. `allowed` (from a person filter) limits to those paths. */
export function visibleFiles(
  files: readonly ListedFile[],
  opts: {
    query: string;
    kind: KindFilter;
    sort: SortKey;
    allowed?: ReadonlySet<string> | null;
    category?: string | null;
    batch?: string | null;
    since?: number | null;
  },
): ListedFile[] {
  const q = opts.query.trim().toLocaleLowerCase();
  // Lists Bowerly keeps are dated by when the file was sorted, pinned or used.
  const time = (f: ListedFile) => f.at ?? f.modifiedMs ?? 0;
  const out = files.filter(
    (f) =>
      matchesKind(f.kind, opts.kind) &&
      (!q || f.relPath.toLocaleLowerCase().includes(q)) &&
      (!opts.allowed || opts.allowed.has(f.pathText)) &&
      (!opts.category || f.category === opts.category) &&
      (!opts.batch || f.batchId === opts.batch) &&
      (opts.since == null || time(f) >= opts.since),
  );
  const by: Record<SortKey, (a: ListedFile, b: ListedFile) => number> = {
    name: (a, b) => collator.compare(a.relPath, b.relPath),
    newest: (a, b) => time(b) - time(a) || collator.compare(a.relPath, b.relPath),
    oldest: (a, b) => time(a) - time(b) || collator.compare(a.relPath, b.relPath),
    largest: (a, b) => b.size - a.size || collator.compare(a.relPath, b.relPath),
  };
  return out.sort(by[opts.sort]);
}

/**
 * Shift-click: selects every file between the anchor and `target` (in the
 * order shown). Without an anchor still visible, toggles only `target`.
 */
export function selectRange(
  order: readonly string[],
  selected: ReadonlySet<string>,
  anchor: string | null,
  target: string,
): Set<string> {
  const next = new Set(selected);
  const a = anchor ? order.indexOf(anchor) : -1;
  const b = order.indexOf(target);
  if (a < 0 || b < 0) {
    if (next.has(target)) next.delete(target);
    else next.add(target);
    return next;
  }
  const [from, to] = a < b ? [a, b] : [b, a];
  for (let i = from; i <= to; i++) next.add(order[i]!);
  return next;
}
