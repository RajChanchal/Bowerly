import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { Sparkles, CheckCircle2, AlertTriangle, ExternalLink } from "lucide-react";
import { Skeleton } from "@/components/ui/skeleton";
import { Button } from "@/components/ui/button";
import { formatBytes, formatNumber } from "@/lib/format";
import { isTauri, type ModelView } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useCatalog } from "../queries";
import { useWizard } from "../store";
import { StepHeading } from "../StepHeading";
import { LinkModel } from "../LinkModel";

export function ModelStep() {
  const { t } = useTranslation();
  const { data, isLoading, isError, refetch } = useCatalog();
  const { modelId, setModel } = useWizard();

  // Preselect the recommendation (or the already-installed model) once.
  useEffect(() => {
    if (!data || modelId) return;
    const installed = data.models.find((m) => m.install.state === "installed");
    const pick = installed?.id ?? data.recommendedId ?? data.models.find(usable)?.id;
    if (pick) setModel(pick);
  }, [data, modelId, setModel]);

  return (
    <>
      <StepHeading title={t("setup.model.title")} body={t("setup.model.body")} id="model-title" />
      {isError && (
        <div role="alert" className="flex items-center gap-3 rounded-xl bg-destructive/10 p-4 text-sm">
          <AlertTriangle className="size-4 shrink-0 text-destructive" aria-hidden />
          {t("setup.model.loadError")}
          <Button size="sm" variant="outline" className="ms-auto" onClick={() => void refetch()}>
            {t("setup.model.retry")}
          </Button>
        </div>
      )}
      {isLoading ? (
        <div className="grid gap-3 md:grid-cols-3">
          {Array.from({ length: 3 }, (_, i) => (
            <Skeleton key={i} className="h-72 rounded-2xl" />
          ))}
        </div>
      ) : (
        data && (
          <RadioGroupPrimitive.Root
            value={modelId ?? ""}
            onValueChange={setModel}
            aria-labelledby="model-title"
            className="grid gap-3 md:grid-cols-3"
          >
            {data.models.map((m) => (
              <ModelCard key={m.id} model={m} recommended={m.id === data.recommendedId} />
            ))}
          </RadioGroupPrimitive.Root>
        )
      )}
      {data && <LinkModel onLinked={setModel} className="mt-4" />}
    </>
  );
}

const usable = (m: ModelView) => m.install.state === "installed" || (m.fitsRam && m.fitsDisk);

function ModelCard({ model: m, recommended }: { model: ModelView; recommended: boolean }) {
  const { t } = useTranslation();
  const disabled = !usable(m);
  const reason = !m.fitsRam ? t("setup.model.tooLittleRam") : !m.fitsDisk ? t("setup.model.tooLittleDisk") : null;

  const openLicense = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isTauri()) {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(m.license.url);
    } else window.open(m.license.url, "_blank", "noopener");
  };

  return (
    <div className="relative">
      <RadioGroupPrimitive.Item
        value={m.id}
        disabled={disabled}
        className={cn(
          "flex h-full w-full flex-col rounded-2xl border-2 bg-card p-5 pb-14 text-start shadow-soft transition-[border-color,box-shadow,background-color]",
          "hover:border-brand/40 data-[state=checked]:border-brand data-[state=checked]:bg-brand-tint/30 data-[state=checked]:shadow-lift",
          "disabled:cursor-not-allowed disabled:opacity-55 disabled:hover:border-border",
        )}
      >
        <div className="flex min-h-6 flex-wrap items-center gap-1.5">
          {recommended && (
            <span className="inline-flex items-center gap-1 rounded-full bg-brand px-2 py-0.5 text-xs font-semibold text-primary-foreground">
              <Sparkles className="size-3" aria-hidden />
              {t("setup.model.recommended")}
            </span>
          )}
          {m.install.state === "installed" && (
            <span className="inline-flex items-center gap-1 rounded-full bg-success/15 px-2 py-0.5 text-xs font-semibold text-success">
              <CheckCircle2 className="size-3" aria-hidden />
              {m.linked ? t("setup.model.linked") : t("setup.model.installed")}
            </span>
          )}
        </div>
        <span className="mt-3 text-xs font-medium uppercase tracking-wide text-muted-foreground">
          {t(`setup.model.tier.${m.tier}`)}
        </span>
        <span className="text-lg font-semibold">
          <bdi translate="no">{m.name}</bdi>
        </span>
        <span className="text-xs text-muted-foreground">
          <bdi>{m.quant}</bdi>
        </span>

        <dl className="mt-4 grid grid-cols-2 gap-x-3 gap-y-2 text-sm">
          <dt className="text-muted-foreground">{t("setup.model.size")}</dt>
          <dd className="text-end font-medium tabular">{formatBytes(m.totalSize)}</dd>
          <dt className="text-muted-foreground">{t("setup.model.ram")}</dt>
          <dd className="text-end font-medium tabular">{t("setup.model.ramValue", { gb: formatNumber(m.ramMinGB) })}</dd>
        </dl>
        <div className="mt-3 space-y-2">
          <Meter label={t("setup.model.speed")} value={m.speed} />
          <Meter label={t("setup.model.accuracy")} value={m.accuracy} />
        </div>
        {reason && (
          <p className="mt-3 flex items-center gap-1.5 text-xs font-medium text-destructive">
            <AlertTriangle className="size-3.5 shrink-0" aria-hidden />
            {reason}
          </p>
        )}
      </RadioGroupPrimitive.Item>
      {/* Outside the radio button so it stays independently focusable. */}
      <button
        type="button"
        onClick={openLicense}
        className="absolute inset-x-5 bottom-4 flex items-center gap-1.5 rounded text-xs text-muted-foreground hover:text-foreground"
      >
        {t("setup.model.license")}:
        <bdi className="font-medium">{m.license.id}</bdi>
        <ExternalLink className="size-3" aria-hidden />
      </button>
    </div>
  );
}

function Meter({ label, value }: { label: string; value: number }) {
  return (
    <div className="flex items-center gap-3 text-xs">
      <span className="w-20 shrink-0 text-muted-foreground">{label}</span>
      <span className="flex flex-1 gap-1" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={5} aria-valuenow={value}>
        {Array.from({ length: 5 }, (_, i) => (
          <span key={i} className={cn("h-1.5 flex-1 rounded-full", i < value ? "bg-brand" : "bg-muted")} />
        ))}
      </span>
    </div>
  );
}
