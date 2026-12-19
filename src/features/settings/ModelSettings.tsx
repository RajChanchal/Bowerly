import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { AlertTriangle, BrainCircuit, CheckCircle2, Download, ExternalLink, LoaderCircle, Pause, Play, RotateCcw, Sparkles, Trash2, Unlink, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { errorCode, openExternal, setupApi, type ModelView, type Settings } from "@/lib/api";
import { formatBytes, formatNumber, formatPercent } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useDownloads } from "@/stores/downloads";
import { useSettings } from "@/stores/settings";
import { useCatalog } from "@/features/setup/queries";
import { LinkModel } from "@/features/setup/LinkModel";
import { SettingRow, SettingsSection } from "./SettingRow";

type Save = (patch: Partial<Settings>) => Promise<void>;

/** AI model management: which model sorts, plus download / delete with disk usage. */
export function ModelSettings({ activeId, save }: { activeId: string | null; save: Save }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const { data, isLoading, isError, refetch } = useCatalog();
  const [deleting, setDeleting] = useState<ModelView | null>(null);
  const installed = data?.models.filter((m) => m.install.state === "installed") ?? [];
  // Linked models are read from files elsewhere: they take no space in Bowerly's folder.
  const own = installed.filter((m) => !m.linked);
  const linked = installed.length - own.length;
  const used = own.reduce((sum, m) => sum + m.totalSize, 0);
  const onLinked = (id: string) => {
    void qc.invalidateQueries({ queryKey: ["storage"] });
    const name = data?.models.find((m) => m.id === id)?.name ?? id;
    if (useSettings.getState().settings.activeModelId === null)
      save({ activeModelId: id }).catch(() => toast.error(t("errors.settingsSave")));
    toast.success(t("settings.model.ready", { name }));
  };

  return (
    <SettingsSection id="model" title={t("settings.model.section")}>
      <SettingRow
        icon={BrainCircuit}
        title={t("settings.model.title")}
        labelId="model-label"
        hint={
          installed.length
            ? [
                own.length > 0 && t("settings.model.usage", { count: own.length, n: formatNumber(own.length), size: formatBytes(used) }),
                linked > 0 && t("settings.model.usageLinked", { count: linked, n: formatNumber(linked) }),
              ]
                .filter(Boolean)
                .join(" ")
            : t("settings.model.none")
        }
        below={
          <div className="mt-4">
            {isError ? (
              <div role="alert" className="flex flex-wrap items-center gap-3 rounded-xl bg-destructive/10 p-4 text-sm">
                <AlertTriangle className="size-4 shrink-0 text-destructive" aria-hidden />
                {t("setup.model.loadError")}
                <Button size="sm" variant="outline" className="ms-auto" onClick={() => void refetch()}>
                  {t("setup.model.retry")}
                </Button>
              </div>
            ) : isLoading || !data ? (
              <div className="flex flex-col gap-2">
                {Array.from({ length: 3 }, (_, i) => (
                  <Skeleton key={i} className="h-20 rounded-xl" />
                ))}
              </div>
            ) : (
              <ul aria-labelledby="model-label" className="flex flex-col gap-2">
                {data.models.map((m) => (
                  <ModelRow
                    key={m.id}
                    model={m}
                    active={m.id === activeId}
                    recommended={m.id === data.recommendedId}
                    save={save}
                    onDelete={() => setDeleting(m)}
                  />
                ))}
              </ul>
            )}
            {data && <LinkModel onLinked={onLinked} className="mt-3" />}
          </div>
        }
      />
      <DeleteModelDialog
        model={deleting}
        active={deleting?.id === activeId}
        fallback={installed.find((m) => m.id !== deleting?.id) ?? null}
        save={save}
        onClose={() => setDeleting(null)}
      />
    </SettingsSection>
  );
}

function ModelRow({
  model: m,
  active,
  recommended,
  save,
  onDelete,
}: {
  model: ModelView;
  active: boolean;
  recommended: boolean;
  save: Save;
  onDelete: () => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const progress = useDownloads((s) => s.byModel[m.id]);
  const clearProgress = useDownloads((s) => s.clear);
  const installed = m.install.state === "installed";
  const partial = m.install.state === "partial" ? m.install.downloadedBytes : 0;
  const phase = progress?.phase === "cancelled" || progress?.phase === "completed" ? undefined : progress?.phase;
  const received = phase ? progress!.receivedBytes : partial;
  const fraction = m.totalSize > 0 ? received / m.totalSize : 0;
  const canDownload = m.fitsDisk;

  // A finished download: refresh install state, and use it if nothing is in use yet.
  useEffect(() => {
    if (progress?.phase !== "completed") return;
    clearProgress(m.id);
    void qc.invalidateQueries({ queryKey: ["catalog"] });
    void qc.invalidateQueries({ queryKey: ["storage"] });
    // Nothing in use yet (e.g. the active model was deleted): this one takes over.
    if (useSettings.getState().settings.activeModelId === null)
      save({ activeModelId: m.id }).catch(() => toast.error(t("errors.settingsSave")));
    toast.success(t("settings.model.ready", { name: m.name }));
  }, [progress?.phase, m.id, m.name, qc, save, clearProgress, t]);

  const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
  const start = () => setupApi.startDownload(m.id).catch(fail);
  const cancel = () =>
    setupApi
      .cancelDownload(m.id)
      .then(() => qc.invalidateQueries({ queryKey: ["catalog"] }))
      .catch(fail);
  const use = () =>
    save({ activeModelId: m.id })
      .then(() => toast.success(t("settings.model.switched", { name: m.name })))
      .catch(() => toast.error(t("errors.settingsSave")));

  return (
    <li
      className={cn(
        "rounded-xl border p-4 transition-colors",
        active ? "border-brand bg-brand-tint/40" : "bg-background/40",
      )}
    >
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <div className="min-w-48 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-semibold">
              <bdi translate="no">{m.name}</bdi>
            </span>
            {active && (
              <span className="inline-flex items-center gap-1 rounded-full bg-brand px-2 py-0.5 text-xs font-semibold text-primary-foreground">
                <CheckCircle2 className="size-3" aria-hidden />
                {t("settings.model.inUse")}
              </span>
            )}
            {!active && installed && (
              <span className="rounded-full bg-success/15 px-2 py-0.5 text-xs font-semibold text-success">
                {m.linked ? t("setup.model.linked") : t("setup.model.installed")}
              </span>
            )}
            {recommended && (
              <span className="inline-flex items-center gap-1 rounded-full border border-brand/40 px-2 py-0.5 text-xs font-medium text-brand">
                <Sparkles className="size-3" aria-hidden />
                {t("setup.model.recommended")}
              </span>
            )}
          </div>
          <p className="mt-0.5 text-sm text-muted-foreground">
            {t(`setup.model.tier.${m.tier}`)} · <span className="tabular">{formatBytes(m.totalSize)}</span> ·{" "}
            <bdi>{t("setup.model.ramValue", { gb: formatNumber(m.ramMinGB) })}</bdi> ·{" "}
            <button
              type="button"
              onClick={() => void openExternal(m.license.url)}
              className="inline-flex items-center gap-1 rounded underline-offset-2 hover:text-foreground hover:underline focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
            >
              <bdi>{m.license.id}</bdi>
              <ExternalLink className="size-3" aria-hidden />
              <span className="sr-only">{t("settings.model.licenseOf", { name: m.name })}</span>
            </button>
          </p>
          {m.linked && (
            <p className="mt-1 flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
              <span className="shrink-0">{t("settings.model.linkedFrom")}</span>
              <bdi dir="ltr" translate="no" title={m.linked.path} className="min-w-0 truncate font-mono">
                {m.linked.path}
              </bdi>
            </p>
          )}
          {m.linked?.missing && !phase && (
            <p className="mt-1 flex items-center gap-1.5 text-xs font-medium text-destructive">
              <AlertTriangle className="size-3.5 shrink-0" aria-hidden />
              {t("settings.model.linkedMissing")}
            </p>
          )}
          {!installed && !phase && !m.fitsRam && (
            <p className="mt-1 flex items-center gap-1.5 text-xs font-medium text-foreground">
              <AlertTriangle className="size-3.5 shrink-0 text-warning" aria-hidden />
              {t("setup.model.tooLittleRam")}
            </p>
          )}
          {!installed && !phase && !canDownload && (
            <p className="mt-1 flex items-center gap-1.5 text-xs font-medium text-destructive">
              <AlertTriangle className="size-3.5 shrink-0" aria-hidden />
              {t("setup.model.tooLittleDisk")}
            </p>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {installed && !active && (
            <Button size="sm" onClick={() => void use()}>
              {t("settings.model.use")}
            </Button>
          )}
          {(installed || m.linked) && (
            <Button size="sm" variant="ghost" className="gap-1.5 text-destructive hover:text-destructive" onClick={onDelete}>
              {m.linked ? <Unlink className="size-4" aria-hidden /> : <Trash2 className="size-4" aria-hidden />}
              {m.linked ? t("settings.model.forget") : t("settings.model.delete")}
              <span className="sr-only"> {m.name}</span>
            </Button>
          )}
          {!installed && !phase && partial === 0 && (
            <Button size="sm" variant="outline" className="gap-1.5" disabled={!canDownload} onClick={() => void start()}>
              <Download className="size-4" aria-hidden />
              {t("settings.model.download")}
              <span className="sr-only"> {m.name}</span>
            </Button>
          )}
          {!installed && (phase === "paused" || (!phase && partial > 0)) && (
            <Button size="sm" variant="outline" className="gap-1.5" onClick={() => void start()}>
              <Play className="size-4 flip-rtl" aria-hidden />
              {t("setup.download.resume")}
            </Button>
          )}
          {phase === "downloading" && (
            <Button size="sm" variant="outline" className="gap-1.5" onClick={() => void setupApi.pauseDownload(m.id)}>
              <Pause className="size-4" aria-hidden />
              {t("setup.download.pause")}
            </Button>
          )}
          {phase === "failed" && (
            <Button size="sm" variant="outline" className="gap-1.5" onClick={() => void start()}>
              <RotateCcw className="size-4" aria-hidden />
              {t("setup.download.retry")}
            </Button>
          )}
          {phase === "verifying" && <LoaderCircle className="size-5 animate-spin text-muted-foreground motion-reduce:animate-none" aria-hidden />}
          {!installed && (phase === "downloading" || phase === "paused" || phase === "failed" || (!phase && partial > 0)) && (
            <Button size="sm" variant="ghost" className="gap-1.5 text-muted-foreground" onClick={() => void cancel()}>
              <X className="size-4" aria-hidden />
              {t("setup.download.cancel")}
            </Button>
          )}
        </div>
      </div>

      {!installed && (phase || partial > 0) && (
        <div className="mt-3">
          <Progress
            value={phase === "verifying" ? 100 : fraction * 100}
            aria-label={t("settings.model.progressOf", { name: m.name })}
            className={phase === "verifying" ? "animate-pulse motion-reduce:animate-none" : undefined}
          />
          <p className="mt-1.5 text-xs text-muted-foreground tabular">
            {phase === "verifying"
              ? t("setup.download.verifying")
              : `${t("setup.download.progress", { received: formatBytes(received), total: formatBytes(m.totalSize) })} · ${formatPercent(fraction)}`}
            {phase === "downloading" && progress!.bytesPerSec > 0 && ` · ${t("setup.download.speed", { speed: formatBytes(progress!.bytesPerSec) })}`}
            {(phase === "paused" || (!phase && partial > 0)) && ` · ${t("setup.download.paused")}`}
          </p>
        </div>
      )}
      {phase === "failed" && (
        <p role="alert" className="mt-3 rounded-lg bg-destructive/10 p-2.5 text-sm">
          {t(`setup.download.errors.${progress?.errorCode ?? "generic"}`, { defaultValue: t("setup.download.errors.generic") })}
        </p>
      )}
    </li>
  );
}

function DeleteModelDialog({
  model,
  active,
  fallback,
  save,
  onClose,
}: {
  model: ModelView | null;
  active: boolean;
  /** Another installed model to switch to when the active one is deleted. */
  fallback: ModelView | null;
  save: Save;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);

  const confirm = async () => {
    if (!model) return;
    setBusy(true);
    try {
      await setupApi.deleteModel(model.id);
      if (active) await save({ activeModelId: fallback?.id ?? null });
      await qc.invalidateQueries({ queryKey: ["catalog"] });
      await qc.invalidateQueries({ queryKey: ["storage"] });
      toast.success(
        active && fallback
          ? t(model.linked ? "settings.model.forgotSwitched" : "settings.model.deletedSwitched", { name: model.name, other: fallback.name })
          : t(model.linked ? "settings.model.forgot" : "settings.model.deleted", { name: model.name }),
      );
      onClose();
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open={model !== null} onOpenChange={(o) => !o && !busy && onClose()}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{t(model?.linked ? "settings.model.forgetTitle" : "settings.model.deleteTitle", { name: model?.name ?? "" })}</DialogTitle>
          <DialogDescription>
            {model?.linked ? t("settings.model.forgetBody") : t("settings.model.deleteBody", { size: model ? formatBytes(model.totalSize) : "" })}{" "}
            {active && (fallback ? t("settings.model.deleteActiveSwitch", { other: fallback.name }) : t("settings.model.deleteActiveNone"))}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </Button>
          <Button variant="destructive" onClick={() => void confirm()} disabled={busy} className="gap-2">
            {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
            {model?.linked ? t("settings.model.forgetConfirm") : t("settings.model.deleteConfirm")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
