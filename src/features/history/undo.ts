import type { IssueKind, UndoChoice } from "@/lib/api";

/**
 * The one choice that restores a file with these issues, or null if it
 * can't be restored (missing). Occupied always means a new name: Bowerly
 * never overwrites.
 */
export function restoreChoice(kinds: IssueKind[]): UndoChoice | null {
  if (kinds.includes("missing")) return null;
  return kinds.includes("occupied") ? "rename" : "force";
}
