import { describe, expect, it } from "vitest";
import { duplicatesFolderName, numberedName, splitName } from "./naming";
import { restoreChoice } from "@/features/history/undo";

describe("naming previews (mirror core::naming)", () => {
  it("splits like the backend", () => {
    expect(splitName("archive.tar.gz")).toEqual(["archive.tar", "gz"]);
    expect(splitName(".env")).toEqual([".env", null]);
    expect(splitName("README")).toEqual(["README", null]);
    expect(splitName("name.")).toEqual(["name.", null]);
  });
  it("numbers and names duplicates folders", () => {
    expect(numberedName("photo.jpg", 1)).toBe("photo-01.jpg");
    expect(numberedName("photo.jpg", 100)).toBe("photo-100.jpg");
    expect(numberedName("README", 2)).toBe("README-02");
    expect(duplicatesFolderName("photo.jpg")).toBe("photo-duplicates");
    expect(duplicatesFolderName("سنڌ.pdf")).toBe("سنڌ-duplicates");
  });
});

describe("undo choices", () => {
  it("never offers overwrite: occupied → rename, changed → force, missing → none", () => {
    expect(restoreChoice(["occupied"])).toBe("rename");
    expect(restoreChoice(["changed", "occupied"])).toBe("rename");
    expect(restoreChoice(["changed"])).toBe("force");
    expect(restoreChoice(["missing"])).toBeNull();
  });
});
