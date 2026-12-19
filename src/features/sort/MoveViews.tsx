import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { motion } from "motion/react";
import { Link } from "@tanstack/react-router";
import { toast } from "sonner";
import { CircleCheck, CircleAlert, FolderOpen, GalleryVerticalEnd, History, LoaderCircle, RotateCcw, Square, Undo2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { formatNumber, formatPercent } from "@/lib/format";
import { errorCode, historyApi, isTauri, moveApi, type MoveSnapshot } from "@/lib/api";
import { cn } from "@/lib/utils";
import { CategoryLabel } from "./CategoryLabel";
import { BatchFiles } from "@/features/history/BatchFiles";
import { UndoDialog } from "@/features/history/UndoDialog";
import type { UndoTarget } from "@/lib/api";
import { useShowcase } from "@/features/showcase/store";

/** Collapsed lists render at most this many rows (no virtualization needed). */
const LIST_CAP = 300;

/** While files are being moved. */
export function MovingView({ snap }: { snap: MoveSnapshot }) {
  const { t } = useTranslation();
  const { done, total, current } = snap.progress;
  const fraction = total > 0 ? done / total : 0;
  const [stopping, setStopping] = useState(false);
  return (
    <motion.section initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} aria-labelledby="moving-title" className="space-y-5">
      <div className="rounded-2xl border bg-card p-6 shadow-soft">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex min-w-0 items-center gap-3">
            <span className="grid size-11 shrink-0 place-items-center rounded-xl bg-brand-tint text-brand">
              <LoaderCircle className="size-5 animate-spin motion-reduce:animate-none" aria-hidden />
            </span>
            <div className="min-w-0">
              <h2 id="moving-title" className="font-semibold">
                {stopping ? t("sort.moving.stopping") : t("sort.moving.title")}
              </h2>
              <p dir="auto" className="filename truncate text-sm text-muted-foreground" title={snap.folder}>
                {snap.folder}
              </p>
            </div>
          </div>
          <Button
            variant="ghost"
            disabled={stopping}
            onClick={() => {
              setStopping(true);
              void moveApi.cancel(snap.jobId);
            }}
            className="gap-2 text-destructive hover:text-destructive"
          >
            <Square className="size-3.5 fill-current" aria-hidden />
            {t("sort.moving.stop")}
          </Button>
        </div>
        <div className="mt-5 mb-2 flex flex-wrap items-baseline justify-between gap-2 text-sm">
          <p className="font-medium" aria-live="polite">
            {t("sort.moving.progress", { done: formatNumber(done), total: formatNumber(total), count: total })}
          </p>
          <p className="tabular text-muted-foreground">{formatPercent(fraction)}</p>
        </div>
        <Progress value={fraction * 100} aria-label={t("sort.moving.progressLabel")} className="h-2.5" />
        <p className="mt-3 h-5 truncate text-sm text-muted-foreground">
          {current && (
            <>
              {t("sort.moving.current")} <bdi className="filename text-foreground">{current}</bdi>
            </>
          )}
        </p>
        <p className="mt-2 text-xs text-muted-foreground">{t("sort.moving.stopHint")}</p>
      </div>
    </motion.section>
  );
}

/** After moving: summary, failures, the moved files, and undo. */
export function ResultsView({ snap, onStartOver }: { snap: MoveSnapshot; onStartOver: () => void }) {
  const { t } = useTranslation();
  const [undo, setUndo] = useState<{ target: UndoTarget; label: string } | null>(null);
  const [undone, setUndone] = useState(false);
  const { moved, total } = snap.progress;
  const cats = useMemo(() => Object.entries(snap.byCategory).sort((a, b) => b[1] - a[1]), [snap.byCategory]);
  const leftInPlace = snap.kept + snap.unchanged + snap.blocked + (total - snap.progress.done);
  const failed = snap.failures.length;
  const stopped = snap.state === "cancelled";
  const broken = snap.state === "failed";

  const openFolder = async () => {
    try {
      await historyApi.openFolder(snap.jobId);
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    }
  };

  const title = broken
    ? t("sort.results.failedTitle")
    : undone
      ? t("sort.results.undoneTitle")
      : stopped
        ? t("sort.results.stoppedTitle", { count: moved, n: formatNumber(moved), total: formatNumber(total) })
        : t("sort.results.title", { count: moved, n: formatNumber(moved) });

  return (
    <motion.section initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} aria-labelledby="results-title" className="space-y-5">
      <div className="flex flex-wrap items-start gap-4 rounded-2xl border bg-card p-6 shadow-soft">
        <span
          className={cn(
            "grid size-12 shrink-0 place-items-center rounded-2xl",
            broken || failed > 0 || stopped ? "bg-warning/15 text-warning" : "bg-success/15 text-success",
          )}
        >
          {broken || failed > 0 ? <CircleAlert className="size-6" aria-hidden /> : <CircleCheck className="size-6" aria-hidden />}
        </span>
        <div className="min-w-0 flex-1">
          <h2 id="results-title" className="text-xl font-semibold text-balance">
            {title}
          </h2>
          <p className="mt-1 text-sm text-muted-foreground text-pretty">
            {broken
              ? t(`errors.codes.${snap.error?.code ?? "generic"}`, { defaultValue: t("errors.generic") })
              : undone
                ? t("sort.results.undoneBody")
                : t("sort.results.body")}
          </p>
          <p dir="auto" className="filename mt-1 flex items-center gap-1.5 truncate text-xs text-muted-foreground" title={snap.folder}>
            <FolderOpen className="size-3.5 shrink-0" aria-hidden />
            {snap.folder}
          </p>
        </div>
      </div>

      <dl className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Stat label={t("sort.results.stats.moved")} value={formatNumber(moved)} />
        <Stat label={t("sort.results.stats.folders")} value={formatNumber(snap.foldersCreated)} />
        <Stat label={t("sort.results.stats.failed")} value={formatNumber(failed)} warn={failed > 0} />
        <Stat label={t("sort.results.stats.left")} value={formatNumber(leftInPlace)} />
      </dl>

      {cats.length > 0 && (
        <ul className="flex flex-wrap gap-2" aria-label={t("sort.results.byCategory")}>
          {cats.map(([id, n]) => (
            <li key={id} className="inline-flex items-center gap-2 rounded-full border bg-card px-3 py-1.5 text-sm shadow-soft">
              <CategoryLabel id={id} />
              <span className="tabular rounded-full bg-muted px-1.5 text-xs font-semibold">{formatNumber(n)}</span>
            </li>
          ))}
        </ul>
      )}

      {failed > 0 && (
        <details className="rounded-2xl border border-warning/40 bg-warning/5 shadow-soft" open={failed <= 5}>
          <summary className="cursor-pointer select-none p-4 text-sm font-medium">
            {t("sort.results.failuresTitle", { count: failed, n: formatNumber(failed) })}
          </summary>
          <ul className="max-h-56 divide-y overflow-auto overscroll-contain border-t text-sm">
            {snap.failures.slice(0, LIST_CAP).map((f) => (
              <li key={f.id} className="flex items-center justify-between gap-3 px-4 py-2">
                <bdi className="filename truncate">{f.name}</bdi>
                <span className="shrink-0 text-xs text-muted-foreground">{t(`sort.results.failure.${f.code}`)}</span>
              </li>
            ))}
            {failed > LIST_CAP && <li className="px-4 py-2 text-xs text-muted-foreground">+{formatNumber(failed - LIST_CAP)}</li>}
          </ul>
        </details>
      )}

      {snap.inHistory && !undone && (
        <div className="overflow-hidden rounded-2xl border bg-card shadow-soft">
          <h3 className="px-4 pt-4 text-sm font-medium text-muted-foreground">{t("sort.results.filesTitle")}</h3>
          <BatchFiles batchId={snap.jobId} onUndoFile={(r) => setUndo({ target: { type: "file", moveId: r.id }, label: r.fileName })} />
        </div>
      )}

      <div className="sticky bottom-0 z-10 -mx-1 flex flex-wrap items-center justify-between gap-3 rounded-2xl border bg-background/85 p-3 shadow-lift backdrop-blur">
        <div className="flex flex-wrap gap-2">
          <Button variant="ghost" onClick={onStartOver} className="gap-2">
            <RotateCcw className="size-4" aria-hidden />
            {t("sort.results.another")}
          </Button>
          {snap.inHistory && !undone && (
            <Button variant="outline" className="gap-2" onClick={() => setUndo({ target: { type: "batch", batchId: snap.jobId }, label: snap.folder })}>
              <Undo2 className="size-4" aria-hidden />
              {t("sort.results.undo")}
            </Button>
          )}
          {snap.inHistory && (
            <Button variant="ghost" className="gap-2" asChild>
              <Link to="/history">
                <History className="size-4" aria-hidden />
                {t("sort.results.history")}
              </Link>
            </Button>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          {isTauri() && snap.inHistory && (
            <Button variant="outline" className="gap-2" onClick={() => void openFolder()}>
              <FolderOpen className="size-4" aria-hidden />
              {t("sort.results.openFolder")}
            </Button>
          )}
          {!undone && moved > 0 && (
            <Button className="gap-2" asChild>
              <Link to="/showcase" onClick={() => useShowcase.getState().showFolder(snap.folder, true)}>
                <GalleryVerticalEnd className="size-4" aria-hidden />
                {t("sort.results.showcase")}
              </Link>
            </Button>
          )}
        </div>
      </div>

      <UndoDialog
        target={undo?.target ?? null}
        label={undo?.label}
        onOpenChange={(o) => !o && setUndo(null)}
        onDone={() => {
          if (undo?.target.type === "batch") setUndone(true);
        }}
      />
    </motion.section>
  );
}

function Stat({ label, value, warn }: { label: string; value: string; warn?: boolean }) {
  return (
    <div className="rounded-2xl border bg-card p-4 shadow-soft">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className={cn("tabular mt-1 text-2xl font-semibold", warn && "text-warning")}>{value}</dd>
    </div>
  );
}
