import i18n from "@/i18n";
import { getLanguage } from "@/i18n";

const locale = () => getLanguage(i18n.language).intlLocale;

export const formatNumber = (n: number, opts?: Intl.NumberFormatOptions) =>
  new Intl.NumberFormat(locale(), opts).format(n);

/**
 * Wraps text in Unicode isolates (FSI … PDI, invisible). Units like "kB" or
 * "sec" stay Latin in Sindhi (Intl has no Sindhi unit names), and without
 * isolation an RTL paragraph reorders "39 kB" into "kB 39".
 */
export const isolate = (s: string) => `\u2068${s}\u2069`;

/** Isolated, so "3%" keeps its order inside RTL text. */
export const formatPercent = (fraction: number) =>
  isolate(formatNumber(fraction, { style: "percent", maximumFractionDigits: 0 }));

export function formatBytes(bytes: number): string {
  const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return isolate(
    formatNumber(v, {
      style: "unit",
      unit: units[i],
      unitDisplay: "short",
      maximumFractionDigits: v < 10 && i > 0 ? 1 : 0,
    }),
  );
}

export const formatDateTime = (d: Date | string | number) =>
  new Intl.DateTimeFormat(locale(), { dateStyle: "medium", timeStyle: "short" }).format(new Date(d));

export function formatRelative(d: Date | string | number): string {
  const diff = (new Date(d).getTime() - Date.now()) / 1000;
  const rtf = new Intl.RelativeTimeFormat(locale(), { numeric: "auto" });
  const steps: [Intl.RelativeTimeFormatUnit, number][] = [
    ["second", 60], ["minute", 60], ["hour", 24], ["day", 7], ["week", 4.35], ["month", 12], ["year", Infinity],
  ];
  let value = diff;
  for (const [unit, size] of steps) {
    if (Math.abs(value) < size) return rtf.format(Math.round(value), unit);
    value /= size;
  }
  return rtf.format(Math.round(value), "year");
}

/** "1 hr, 5 min" / "42 sec", localized via Intl unit + list formatting. */
export function formatDuration(totalSeconds: number): string {
  const s = Math.max(0, Math.round(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const unit = (v: number, u: "hour" | "minute" | "second") =>
    formatNumber(v, { style: "unit", unit: u, unitDisplay: "short" });
  const parts = h > 0 ? [unit(h, "hour"), unit(m, "minute")] : m > 0 ? [unit(m, "minute")] : [unit(sec, "second")];
  return isolate(new Intl.ListFormat(locale(), { style: "narrow", type: "unit" }).format(parts));
}

/** "a, b and c" in the app's language; each item is isolated so names keep their own direction. */
export const formatList = (items: string[]) =>
  new Intl.ListFormat(locale(), { style: "long", type: "conjunction" }).format(items.map(isolate));
