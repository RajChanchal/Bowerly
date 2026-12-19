import { changeLanguage } from "@/i18n";
import { formatBytes, formatDateTime, formatDuration, formatNumber, formatPercent } from "./format";

describe("format", () => {
  afterEach(async () => changeLanguage("en"));

  it("formats bytes with sensible units", () => {
    expect(formatBytes(512)).toMatch(/512/);
    expect(formatBytes(1536)).toMatch(/1\.5\s?kB/i);
    expect(formatBytes(3 * 1024 ** 3)).toMatch(/3\s?GB/);
  });

  it("uses Latin digits in Sindhi (what Sindhi readers expect), with Sindhi words", async () => {
    await changeLanguage("sd");
    expect(formatNumber(19)).toBe("19");
    expect(formatNumber(1234567)).toMatch(/^1.234.567$/);
    expect(formatPercent(0.19)).toMatch(/19/);
    expect(formatPercent(0.19)).not.toMatch(/[\u0660-\u0669\u06F0-\u06F9]/);
    expect(formatDateTime("2026-12-18T10:00:00Z")).not.toMatch(/[\u0660-\u0669\u06F0-\u06F9]/);
    expect(formatDateTime("2026-12-18T10:00:00Z")).toMatch(/2026/);
    expect(formatDuration(125)).toMatch(/2/);
  });
});

describe("formatDuration", () => {
  it("picks sensible units", () => {
    expect(formatDuration(42)).toMatch(/42\s?sec/);
    expect(formatDuration(125)).toMatch(/^\u20682\s?min\u2069$/);
    expect(formatDuration(3900)).toMatch(/1\s?hr.*5\s?min/);
  });
});

describe("bidi isolation", () => {
  it("isolates unit strings so RTL text can't reorder them", () => {
    for (const s of [formatBytes(39 * 1024), formatDuration(2)]) {
      expect(s.startsWith("\u2068") && s.endsWith("\u2069")).toBe(true);
    }
  });
});
