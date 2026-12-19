import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { motion } from "motion/react";
import { LoaderCircle, Pause, Play, Square, FolderOpen } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { FileKindIcon } from "@/components/FileKindIcon";
import { formatDuration, formatNumber, formatPercent } from "@/lib/format";
import { sortApi, type AnalysisSnapshot } from "@/lib/api";
import { cn } from "@/lib/utils";
import { countByCategory, estimateSecondsLeft, useAnalysis } from "./analysis";
import { CategoryLabel } from "./CategoryLabel";

/** Live view while a folder is being analyzed. */
export function AnalysisLive({ snap }: { snap: AnalysisSnapshot }) {
  const { t } = useTranslation();
  const done = snap.items.length;
  const total = snap.total;
  const fraction = total > 0 ? done / total : 0;
  const paused = snap.state === "paused";
  const busyLabel = t(`sort.analysis.state.${snap.state}`);
  const samples = useAnalysis((s) => s.samples);
  const eta = snap.state === "running" ? estimateSecondsLeft(samples, total) : null;
  const counts = useMemo(() => [...countByCategory(snap.items).entries()].sort((a, b) => b[1] - a[1]), [snap.items]);
  // Items arrive roughly in id order, so the highest ids are the newest.
  const recent = snap.items.slice(-6).reverse();

  return (
    <motion.section
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      aria-labelledby="analysis-title"
      className="space-y-5"
    >
      {/* Header: folder + controls */}
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border bg-card p-5 shadow-soft">
        <div className="flex min-w-0 items-center gap-3">
          <span className="grid size-11 shrink-0 place-items-center rounded-xl bg-brand-tint text-brand">
            <FolderOpen className="size-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h2 id="analysis-title" aria-live="polite" className="font-semibold">
              {busyLabel}
            </h2>
            <p dir="auto" className="filename truncate text-sm text-muted-foreground" title={snap.folder}>
              {snap.folder}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          {(snap.state === "running" || paused) && (
            <Button
              variant="outline"
              onClick={() => void (paused ? sortApi.resume(snap.jobId) : sortApi.pause(snap.jobId))}
              className="gap-2"
            >
              {paused ? <Play className="size-4 flip-rtl" aria-hidden /> : <Pause className="size-4" aria-hidden />}
              {paused ? t("sort.analysis.resume") : t("sort.analysis.pause")}
            </Button>
          )}
          <Button
            variant="ghost"
            onClick={() => void sortApi.cancel(snap.jobId)}
            title={t("sort.analysis.stopHint")}
            className="gap-2 text-destructive hover:text-destructive"
          >
            <Square className="size-3.5 fill-current" aria-hidden />
            {done > 0 ? t("sort.analysis.stopReview") : t("sort.analysis.stop")}
          </Button>
        </div>
      </div>

      {/* Overall progress */}
      <div className="rounded-2xl border bg-card p-5 shadow-soft">
        <div className="mb-3 flex flex-wrap items-baseline justify-between gap-2 text-sm">
          <p className="font-medium">
            {total > 0
              ? t("sort.analysis.progress", { done: formatNumber(done), total: formatNumber(total), count: total })
              : busyLabel}
          </p>
          <p className="tabular text-muted-foreground">
            {total > 0 && formatPercent(fraction)}
            {eta !== null && <span className="ms-2">· {t("sort.analysis.eta", { time: formatDuration(eta) })}</span>}
          </p>
        </div>
        <Progress
          value={total > 0 ? fraction * 100 : null}
          aria-label={t("sort.analysis.progressLabel")}
          className={cn("h-2.5", total === 0 && "animate-pulse")}
        />
      </div>

      <div className="grid gap-5 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
        {/* Current file */}
        <div className="rounded-2xl border bg-card p-5 shadow-soft">
          <h3 className="mb-4 text-sm font-medium text-muted-foreground">{t("sort.analysis.currentTitle")}</h3>
          {/* No exit animations: with fast files (cached, by type) they'd stack up. */}
          {snap.current && !paused ? (
            <motion.div
              key={snap.current.id}
              initial={{ opacity: 0.4, scale: 0.98 }}
              animate={{ opacity: 1, scale: 1 }}
              transition={{ duration: 0.15 }}
              className="flex flex-col items-center text-center"
            >
              <div className="relative mb-4 grid size-32 place-items-center overflow-hidden rounded-2xl bg-muted shadow-soft">
                {snap.current.thumb ? (
                  <img src={snap.current.thumb} alt="" className="size-full object-cover" width={128} height={128} />
                ) : (
                  <FileKindIcon kind={snap.current.kind} className="size-16 rounded-2xl" iconClassName="size-8" />
                )}
                <span className="absolute inset-x-0 bottom-0 h-1 overflow-hidden bg-brand/20">
                  <span className="block h-full w-1/3 animate-[scan_1.2s_ease-in-out_infinite] bg-brand" />
                </span>
              </div>
              <p className="text-xs text-muted-foreground">
                {snap.current.kind === "image" ? t("sort.analysis.looking") : t("sort.analysis.reading")}
              </p>
              <p dir="auto" className="filename mt-1 line-clamp-2 max-w-full font-medium">
                {snap.current.name}
              </p>
            </motion.div>
          ) : (
            <motion.div
              key="idle"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              className="flex flex-col items-center py-8 text-center text-sm text-muted-foreground"
            >
              {paused ? (
                <Pause className="mb-3 size-8" aria-hidden />
              ) : (
                <LoaderCircle className="mb-3 size-8 animate-spin motion-reduce:animate-none" aria-hidden />
              )}
              {busyLabel}
            </motion.div>
          )}
        </div>

        <div className="space-y-5">
          {/* Per-category counters */}
          <div className="rounded-2xl border bg-card p-5 shadow-soft">
            <h3 className="mb-3 text-sm font-medium text-muted-foreground">{t("sort.analysis.countsTitle")}</h3>
            {counts.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t("sort.analysis.countsEmpty")}</p>
            ) : (
              <ul className="flex flex-wrap gap-2">
                {counts.map(([id, n]) => (
                  <motion.li
                    key={id}
                    layout
                    className="inline-flex items-center gap-2 rounded-full border bg-background/60 px-3 py-1.5 text-sm"
                  >
                    <CategoryLabel id={id} />
                    <span className="tabular rounded-full bg-muted px-1.5 text-xs font-semibold">{formatNumber(n)}</span>
                  </motion.li>
                ))}
              </ul>
            )}
          </div>

          {/* Activity feed */}
          <div className="rounded-2xl border bg-card p-5 shadow-soft">
            <h3 className="mb-3 text-sm font-medium text-muted-foreground">{t("sort.analysis.feedTitle")}</h3>
            <ul className="space-y-1">
              {recent.map((it) => (
                <motion.li
                  key={it.id}
                  initial={{ opacity: 0, y: -4 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.15 }}
                  className="flex items-center gap-3 rounded-lg px-1 py-1.5 text-sm"
                >
                  <FileKindIcon kind={it.kind} className="size-7 rounded-lg" iconClassName="size-3.5" />
                  <bdi className="filename min-w-0 flex-1 truncate">{it.name}</bdi>
                  <CategoryLabel id={it.category} className="max-w-[45%] shrink-0 text-muted-foreground" />
                </motion.li>
              ))}
            </ul>
          </div>
        </div>
      </div>
    </motion.section>
  );
}
