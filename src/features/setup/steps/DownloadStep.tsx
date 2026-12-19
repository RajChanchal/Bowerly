import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { motion } from "motion/react";
import { Download, Pause, Play, RotateCcw, X, CheckCircle2, AlertTriangle, ShieldCheck, Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { formatBytes, formatDuration, formatPercent } from "@/lib/format";
import { setupApi, type DownloadPhase } from "@/lib/api";
import { useDownloads } from "@/stores/downloads";
import { useCatalog } from "../queries";
import { useWizard } from "../store";
import { StepHeading } from "../StepHeading";
import { LinkModel } from "../LinkModel";

type View = "idle" | DownloadPhase;

export function DownloadStep() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const { data } = useCatalog();
  const { modelId, next, setModel } = useWizard();
  const progress = useDownloads((s) => (modelId ? s.byModel[modelId] : undefined));
  const model = data?.models.find((m) => m.id === (modelId ?? data.recommendedId));

  const installed = model?.install.state === "installed";
  const partialBytes = model?.install.state === "partial" ? model.install.downloadedBytes : 0;

  let view: View = progress?.phase ?? (installed ? "completed" : partialBytes > 0 ? "paused" : "idle");
  if (view === "cancelled") view = "idle";

  const total = model?.totalSize ?? 0;
  const received = progress && view !== "idle" ? progress.receivedBytes : view === "paused" ? partialBytes : view === "completed" ? total : 0;
  const fraction = total > 0 ? received / total : 0;
  const bps = progress?.bytesPerSec ?? 0;

  // Finished: refresh install state and move on.
  useEffect(() => {
    if (progress?.phase !== "completed") return;
    void qc.invalidateQueries({ queryKey: ["catalog"] });
    const id = setTimeout(next, 900);
    return () => clearTimeout(id);
  }, [progress?.phase, qc, next]);

  if (!model) return null;
  const start = () => void setupApi.startDownload(model.id);
  const errorKey = progress?.errorCode ?? "generic";

  return (
    <>
      <StepHeading title={t("setup.download.title", { name: model.name })} body={t("setup.download.body")} />

      <div className="rounded-2xl border bg-card p-6 shadow-soft">
        <div className="flex items-center gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-brand-tint text-brand">
            {view === "completed" ? (
              <CheckCircle2 className="size-6 text-success" aria-hidden />
            ) : view === "failed" ? (
              <AlertTriangle className="size-6 text-destructive" aria-hidden />
            ) : view === "verifying" ? (
              <ShieldCheck className="size-6" aria-hidden />
            ) : (
              <Download className="size-6" aria-hidden />
            )}
          </span>
          <div className="min-w-0 flex-1">
            <p className="font-semibold">
              <bdi translate="no">{model.name}</bdi>{" "}
              <span className="font-normal text-muted-foreground">
                · <bdi>{model.quant}</bdi>
              </span>
            </p>
            <p className="text-sm text-muted-foreground tabular">
              {view === "idle" && formatBytes(total)}
              {(view === "downloading" || view === "paused") &&
                t("setup.download.progress", { received: formatBytes(received), total: formatBytes(total) })}
              {view === "paused" && ` · ${t("setup.download.paused")}`}
              {view === "verifying" && t("setup.download.verifying")}
              {view === "completed" && t(model.linked ? "setup.download.linkedReady" : "setup.download.completed")}
            </p>
          </div>
          {(view === "downloading" || view === "paused") && (
            <span className="text-2xl font-semibold tabular">{formatPercent(fraction)}</span>
          )}
        </div>

        {/* Announce phase changes only, not every byte-count tick. */}
        <span className="sr-only" aria-live="polite">
          {view === "paused" && t("setup.download.paused")}
          {view === "verifying" && t("setup.download.verifying")}
          {view === "completed" && t(model.linked ? "setup.download.linkedReady" : "setup.download.completed")}
        </span>

        {view !== "idle" && view !== "failed" && (
          <div className="mt-5">
            <Progress
              value={view === "verifying" || view === "completed" ? 100 : fraction * 100}
              aria-label={t("setup.steps.download")}
              className={view === "verifying" ? "animate-pulse" : undefined}
            />
            {view === "downloading" && (
              <div className="mt-2 flex justify-between text-xs text-muted-foreground tabular">
                <span>{bps > 0 ? t("setup.download.speed", { speed: formatBytes(bps) }) : "\u00a0"}</span>
                <span>
                  {bps > 0
                    ? t("setup.download.eta", { time: formatDuration((total - received) / bps) })
                    : t("setup.download.etaUnknown")}
                </span>
              </div>
            )}
          </div>
        )}

        {view === "failed" && (
          <p role="alert" className="mt-5 rounded-xl bg-destructive/10 p-3 text-sm">
            {t(`setup.download.errors.${errorKey}`, { defaultValue: t("setup.download.errors.generic") })}
          </p>
        )}

        <div className="mt-6 flex flex-wrap items-center gap-2">
          {view === "idle" && (
            <Button size="lg" onClick={start} className="gap-2">
              <Download className="size-4" aria-hidden />
              {t("setup.download.start")}
            </Button>
          )}
          {view === "downloading" && (
            <Button variant="secondary" onClick={() => void setupApi.pauseDownload(model.id)} className="gap-2">
              <Pause className="size-4" aria-hidden />
              {t("setup.download.pause")}
            </Button>
          )}
          {view === "paused" && (
            <Button onClick={start} className="gap-2">
              <Play className="size-4 flip-rtl" aria-hidden />
              {t("setup.download.resume")}
            </Button>
          )}
          {view === "failed" && (
            <Button onClick={start} className="gap-2">
              <RotateCcw className="size-4" aria-hidden />
              {t("setup.download.retry")}
            </Button>
          )}
          {view === "verifying" && <Loader2 className="size-5 animate-spin text-muted-foreground" aria-hidden />}
          {(view === "downloading" || view === "paused" || view === "failed") && (
            <Button
              variant="ghost"
              onClick={() => {
                void setupApi.cancelDownload(model.id).then(() => qc.invalidateQueries({ queryKey: ["catalog"] }));
              }}
              className="gap-2 text-muted-foreground"
            >
              <X className="size-4" aria-hidden />
              {t("setup.download.cancel")}
            </Button>
          )}
          {view === "completed" && installed && !progress && (
            <Button size="lg" onClick={next}>
              {t("common.continue")}
            </Button>
          )}
        </div>
      </div>

      {(view === "idle" || view === "failed") && <LinkModel onLinked={setModel} className="mt-4" />}

      <motion.p
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        className="mt-4 flex items-center gap-2 text-xs text-muted-foreground"
      >
        <ShieldCheck className="size-3.5 shrink-0 text-success" aria-hidden />
        {t("setup.download.source")}
      </motion.p>
    </>
  );
}
