import { useTranslation } from "react-i18next";
import { MemoryStick, Cpu, MonitorSmartphone, HardDrive, AlertTriangle } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Skeleton } from "@/components/ui/skeleton";
import { formatBytes } from "@/lib/format";
import { useHardware } from "../queries";
import { StepHeading } from "../StepHeading";

export function DeviceStep() {
  const { t } = useTranslation();
  const { data: hw, isLoading, isError } = useHardware();

  const gpu = hw?.gpus[0];
  const tiles: [LucideIcon, string, string | undefined, string | undefined][] = hw
    ? [
        [MemoryStick, t("setup.device.memory"), formatBytes(hw.totalRamBytes), undefined],
        [Cpu, t("setup.device.processor"), hw.cpuBrand, t("setup.device.cores", { count: hw.cpuCores })],
        [
          MonitorSmartphone,
          t("setup.device.graphics"),
          gpu?.name,
          gpu
            ? gpu.vramBytes
              ? t("setup.device.vram", { size: formatBytes(gpu.vramBytes) })
              : hw.appleSilicon
                ? t("setup.device.unifiedMemory")
                : undefined
            : t("setup.device.noGpu"),
        ],
        [HardDrive, t("setup.device.disk"), formatBytes(hw.freeDiskBytes), undefined],
      ]
    : [];

  return (
    <>
      <StepHeading title={t("setup.device.title")} body={t("setup.device.body")} />
      {isError && (
        <p role="alert" className="mb-4 flex items-center gap-2 rounded-xl bg-warning/12 p-3 text-sm">
          <AlertTriangle className="size-4 shrink-0 text-warning" aria-hidden />
          {t("setup.device.error")}
        </p>
      )}
      <div className="grid gap-3 sm:grid-cols-2" aria-busy={isLoading}>
        {isLoading && <span className="sr-only">{t("setup.device.detecting")}</span>}
        {isLoading
          ? Array.from({ length: 4 }, (_, i) => <Skeleton key={i} className="h-24 rounded-2xl" />)
          : tiles.map(([Icon, label, value, sub]) => (
              <div key={label} className="flex items-start gap-3 rounded-2xl border bg-card p-4 shadow-soft">
                <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-brand-tint text-brand">
                  <Icon className="size-5" aria-hidden />
                </span>
                <div className="min-w-0">
                  <p className="text-sm text-muted-foreground">{label}</p>
                  <p className="truncate font-semibold tabular" dir="auto">
                    {value ?? "—"}
                  </p>
                  {sub && <p className="text-xs text-muted-foreground">{sub}</p>}
                </div>
              </div>
            ))}
      </div>
    </>
  );
}
