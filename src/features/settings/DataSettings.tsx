import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Download, LoaderCircle, ScanFace, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { errorCode, facesApi, historyApi, isTauri } from "@/lib/api";
import { formatNumber } from "@/lib/format";
import { SettingRow } from "./SettingRow";

export function HistorySettings() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState<null | "csv" | "json" | "delete">(null);
  const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));

  const exportAs = async (format: "csv" | "json") => {
    if (!isTauri()) return;
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      defaultPath: `bowerly-history.${format}`,
      filters: [{ name: format.toUpperCase(), extensions: [format] }],
    });
    if (!path) return;
    setBusy(format);
    try {
      const n = await historyApi.exportTo(path, format);
      toast.success(t("settings.exported", { count: n, n: formatNumber(n) }));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  const deleteAll = async () => {
    setBusy("delete");
    try {
      await historyApi.deleteAll();
      await qc.invalidateQueries({ queryKey: ["history"] });
      await qc.invalidateQueries({ queryKey: ["storage"] });
      toast.success(t("settings.historyDeleted"));
      setConfirming(false);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  return (
    <>
      <SettingRow icon={Download} title={t("settings.export")} hint={t("settings.exportHint")} labelId="export-label">
        <div className="flex gap-2" role="group" aria-labelledby="export-label">
          {(["csv", "json"] as const).map((f) => (
            <Button key={f} variant="outline" disabled={busy !== null || !isTauri()} onClick={() => void exportAs(f)} className="gap-2">
              {busy === f && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
              {f.toUpperCase()}
            </Button>
          ))}
        </div>
      </SettingRow>
      <SettingRow icon={Trash2} title={t("settings.deleteHistory")} hint={t("settings.deleteHistoryHint")} labelId="delete-label">
        <Button variant="outline" className="text-destructive hover:text-destructive" disabled={busy !== null} onClick={() => setConfirming(true)}>
          {t("settings.deleteHistoryButton")}
        </Button>
      </SettingRow>
      <Dialog open={confirming} onOpenChange={(o) => busy === null && setConfirming(o)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("settings.deleteHistoryTitle")}</DialogTitle>
            <DialogDescription>{t("settings.deleteHistoryBody")}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirming(false)} disabled={busy !== null}>
              {t("common.cancel")}
            </Button>
            <Button variant="destructive" onClick={() => void deleteAll()} disabled={busy !== null} className="gap-2">
              {busy === "delete" && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
              {t("settings.deleteHistoryConfirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

export function FaceSettings() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);

  const deleteAll = async () => {
    setBusy(true);
    try {
      await facesApi.deleteAll();
      await qc.invalidateQueries({ queryKey: ["faces"] });
      await qc.invalidateQueries({ queryKey: ["face"] });
      toast.success(t("settings.faceDataDeleted"));
      setConfirming(false);
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <SettingRow icon={ScanFace} title={t("settings.deleteFaces")} hint={t("settings.deleteFacesHint")} labelId="faces-label">
        <Button variant="outline" className="text-destructive hover:text-destructive" disabled={busy} onClick={() => setConfirming(true)}>
          {t("settings.deleteFacesButton")}
        </Button>
      </SettingRow>
      <Dialog open={confirming} onOpenChange={(o) => !busy && setConfirming(o)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("settings.deleteFacesTitle")}</DialogTitle>
            <DialogDescription>{t("settings.deleteFacesBody")}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirming(false)} disabled={busy}>
              {t("common.cancel")}
            </Button>
            <Button variant="destructive" onClick={() => void deleteAll()} disabled={busy} className="gap-2">
              {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
              {t("settings.deleteFacesConfirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
