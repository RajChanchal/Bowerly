import { describe, expect, it } from "vitest";
import type { ListedFile } from "@/lib/api";
import { selectRange, sinceFor, visibleFiles } from "./filter";

const f = (relPath: string, kind: ListedFile["kind"], size = 1, modifiedMs = 0): ListedFile => ({
  pathText: `/r/${relPath}`,
  relPath,
  name: relPath.split("/").pop()!,
  ext: null,
  kind,
  size,
  modifiedMs,
});

const files = [f("IMG_10.jpg", "image", 5, 3), f("IMG_9.jpg", "image", 9, 1), f("a/clip.mov", "video", 2, 2), f("doc.pdf", "pdf", 1, 4)];

describe("visibleFiles", () => {
  it("filters by kind and search, sorting names naturally", () => {
    const r = visibleFiles(files, { query: "img", kind: "images", sort: "name" });
    expect(r.map((x) => x.relPath)).toEqual(["IMG_9.jpg", "IMG_10.jpg"]);
  });
  it("sorts by date and size", () => {
    expect(visibleFiles(files, { query: "", kind: "all", sort: "newest" })[0]!.relPath).toBe("doc.pdf");
    expect(visibleFiles(files, { query: "", kind: "all", sort: "largest" })[0]!.relPath).toBe("IMG_9.jpg");
    expect(visibleFiles(files, { query: "", kind: "documents", sort: "name" })).toHaveLength(1);
  });
  it("filters Sorted by Bowerly by category, sort and date sorted", () => {
    const sorted = [
      { ...f("a.jpg", "image", 1, 100), category: "Images", batchId: "b1", at: 5_000 },
      { ...f("b.pdf", "pdf", 1, 900), category: "Documents", batchId: "b2", at: 9_000 },
    ];
    expect(visibleFiles(sorted, { query: "", kind: "all", sort: "name", category: "Images" })).toHaveLength(1);
    expect(visibleFiles(sorted, { query: "", kind: "all", sort: "name", batch: "b2" })[0]!.relPath).toBe("b.pdf");
    expect(visibleFiles(sorted, { query: "", kind: "all", sort: "name", since: 6_000 })).toHaveLength(1);
    // "Newest" uses when it was sorted, not the file's own date.
    expect(visibleFiles(sorted, { query: "", kind: "all", sort: "oldest" })[0]!.relPath).toBe("a.jpg");
  });
  it("starts today at local midnight", () => {
    const now = new Date(2026, 11, 19, 15, 30);
    expect(sinceFor("today", now)).toBe(new Date(2026, 11, 19).getTime());
    expect(sinceFor("any", now)).toBeNull();
  });
  it("limits to allowed paths (a person's photos)", () => {
    const r = visibleFiles(files, { query: "", kind: "all", sort: "name", allowed: new Set(["/r/IMG_9.jpg"]) });
    expect(r).toHaveLength(1);
  });
});

describe("selectRange", () => {
  const order = ["a", "b", "c", "d"];
  it("selects from the anchor to the target in either direction", () => {
    expect([...selectRange(order, new Set(), "b", "d")]).toEqual(["b", "c", "d"]);
    expect([...selectRange(order, new Set(["a"]), "c", "b")].sort()).toEqual(["a", "b", "c"]);
  });
  it("toggles a single file without an anchor", () => {
    expect(selectRange(order, new Set(["c"]), null, "c").size).toBe(0);
  });
});
