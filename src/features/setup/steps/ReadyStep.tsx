import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useDownloads } from "@/stores/downloads";
import { motion } from "motion/react";
import { CheckCircle2, XCircle, Loader2, PartyPopper } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { setupApi } from "@/lib/api";
import { formatDuration } from "@/lib/format";
import { useSettings } from "@/stores/settings";
import { useWizard } from "../store";
import { StepHeading } from "../StepHeading";
import { useCatalog } from "../queries";

export function ReadyStep() {
  const { t } = useTranslation();
  const { modelId: chosen, goTo } = useWizard();
  const { data: catalog } = useCatalog();
  const modelId = chosen ?? catalog?.recommendedId ?? null;
  const update = useSettings((s) => s.update);
  const qc = useQueryClient();
  const redownload = async () => {
    if (!modelId) return;
    await setupApi.deleteModel(modelId);
    useDownloads.getState().clear(modelId);
    await qc.invalidateQueries({ queryKey: ["catalog"] });
    qc.removeQueries({ queryKey: ["selfTest", modelId] });
    goTo("download");
  };
  const { data, isLoading } = useQuery({
    queryKey: ["selfTest", modelId],
    queryFn: () => setupApi.selfTest(modelId!),
    enabled: !!modelId,
    staleTime: Infinity,
  });

  const finish = () =>
    update({ setupComplete: true, activeModelId: modelId }).catch(() => toast.error(t("errors.settingsSave")));

  if (isLoading || !data) {
    return (
      <div className="flex flex-col items-center py-12 text-center" aria-live="polite">
        <Loader2 className="size-10 animate-spin text-brand" aria-hidden />
        <p className="mt-4 font-medium">{t("setup.ready.checking")}</p>
        <p className="mt-1 text-sm text-muted-foreground">{t("setup.ready.checkingHint")}</p>
      </div>
    );
  }

  return (
    <>
      {data.ok ? (
        <motion.div
          initial={{ scale: 0.9, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{ type: "spring", stiffness: 260, damping: 20 }}
          className="mb-6 flex flex-col items-center text-center"
        >
          <span className="grid size-16 place-items-center rounded-3xl bg-success/15 text-success">
            <PartyPopper className="size-8" aria-hidden />
          </span>
          <h2 className="mt-4 text-2xl font-semibold tracking-tight">{t("setup.ready.readyTitle")}</h2>
          <p className="mt-1.5 text-muted-foreground">{t("setup.ready.readyBody")}</p>
        </motion.div>
      ) : (
        <StepHeading title={t("setup.ready.failedTitle")} body={t("setup.ready.failedBody")} />
      )}

      <ul className="mx-auto max-w-md space-y-2" aria-live="polite">
        {data.checks.map((c) => (
          <li key={c.id} className="flex items-start gap-3 rounded-xl border bg-card px-4 py-3 text-sm shadow-soft">
            {c.ok ? (
              <CheckCircle2 className="mt-0.5 size-5 shrink-0 text-success" aria-hidden />
            ) : (
              <XCircle className="mt-0.5 size-5 shrink-0 text-destructive" aria-hidden />
            )}
            <span className="min-w-0">
              {t(`setup.ready.checks.${c.id}`)}
              {c.category && c.elapsedMs != null && (
                <span className="block text-xs text-muted-foreground">
                  {t("setup.ready.sampleResult", {
                    category: t(`setup.ready.sampleCategory.${c.category}`, { defaultValue: c.category }),
                    time: formatDuration(Math.max(1, c.elapsedMs / 1000)),
                    device: t(c.gpu ? "setup.ready.deviceGpu" : "setup.ready.deviceCpu"),
                  })}
                </span>
              )}
              {!c.ok && c.detail && (
                <span className="block text-xs text-destructive" dir="auto">
                  {c.detail}
                </span>
              )}
            </span>
          </li>
        ))}
      </ul>

      <div className="mt-8 flex justify-center">
        {data.ok ? (
          <Button size="lg" onClick={() => void finish()}>
            {t("setup.ready.start")}
          </Button>
        ) : (
          <Button size="lg" onClick={() => void redownload()}>
            {t("setup.ready.redownload")}
          </Button>
        )}
      </div>
    </>
  );
}
