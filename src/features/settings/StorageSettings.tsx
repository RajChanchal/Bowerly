import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { BrainCog, FolderOpen, HardDrive, Images, LoaderCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { errorCode, isTauri, showcaseApi, storageApi } from "@/lib/api";
import { formatBytes, formatNumber } from "@/lib/format";
import { SettingRow, SettingsSection } from "./SettingRow";
import { useStorageInfo } from "./queries";

export function StorageSettings() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const { data: info, isLoading } = useStorageInfo();
  const [busy, setBusy] = useState<null | "thumbs" | "cache">(null);
  const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));

  const run = async (what: "thumbs" | "cache") => {
    setBusy(what);
    try {
      if (what === "thumbs") {
        await showcaseApi.clearThumbnails();
        // Visible tiles ask again and get fresh thumbnails.
        await qc.invalidateQueries({ queryKey: ["thumb"] });
        toast.success(t("settings.storage.thumbsCleared"));
      } else {
        const n = await storageApi.clearClassificationCache();
        toast.success(t("settings.storage.cacheCleared", { count: n, n: formatNumber(n) }));
      }
      await qc.invalidateQueries({ queryKey: ["storage"] });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  const total = info ? info.dbBytes + info.thumbs.bytes + info.models.bytes + info.logs.bytes : 0;
  const size = (bytes: number | undefined) => (bytes === undefined ? "…" : formatBytes(bytes));

  return (
    <SettingsSection id="storage" title={t("settings.storage.section")}>
      <SettingRow
        icon={HardDrive}
        title={t("settings.storage.folder")}
        labelId="data-folder-label"
        hint={
          <>
            <p>{t("settings.storage.folderHint")}</p>
            {isLoading || !info ? (
              <Skeleton className="mt-1.5 h-4 w-64" />
            ) : (
              <>
                <p className="mt-1.5 break-all font-mono text-xs text-foreground/80" dir="ltr" translate="no">
                  {info.dataDir}
                </p>
                <p className="mt-1.5 tabular">
                  {t("settings.storage.breakdown", {
                    total: formatBytes(total),
                    models: formatBytes(info.models.bytes),
                    history: formatBytes(info.dbBytes),
                    thumbs: formatBytes(info.thumbs.bytes),
                    logs: formatBytes(info.logs.bytes),
                  })}
                </p>
              </>
            )}
          </>
        }
      >
        <Button variant="outline" className="gap-2" disabled={!isTauri()} onClick={() => void storageApi.openDataFolder().catch(fail)}>
          <FolderOpen className="size-4" aria-hidden />
          {t("settings.storage.open")}
        </Button>
      </SettingRow>

      <SettingRow
        icon={Images}
        title={t("settings.storage.thumbs")}
        labelId="thumbs-label"
        hint={
          <span className="tabular">
            {info
              ? t("settings.storage.thumbsHint", { count: info.thumbs.files, n: formatNumber(info.thumbs.files), size: size(info.thumbs.bytes) })
              : "\u00a0"}
          </span>
        }
      >
        <Button variant="outline" className="gap-2" disabled={busy !== null || !info?.thumbs.files} onClick={() => void run("thumbs")}>
          {busy === "thumbs" && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
          {t("settings.storage.clear")}
          <span className="sr-only"> {t("settings.storage.thumbs")}</span>
        </Button>
      </SettingRow>

      <SettingRow
        icon={BrainCog}
        title={t("settings.storage.cache")}
        labelId="cache-label"
        hint={
          <span className="tabular">
            {info ? t("settings.storage.cacheHint", { count: info.cacheEntries, n: formatNumber(info.cacheEntries) }) : "\u00a0"}
          </span>
        }
      >
        <Button variant="outline" className="gap-2" disabled={busy !== null || !info?.cacheEntries} onClick={() => void run("cache")}>
          {busy === "cache" && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
          {t("settings.storage.clear")}
          <span className="sr-only"> {t("settings.storage.cache")}</span>
        </Button>
      </SettingRow>
    </SettingsSection>
  );
}
