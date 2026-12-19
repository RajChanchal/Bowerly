import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { LoaderCircle, RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { errorCode, storageApi } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import { SettingRow, SettingsSection } from "./SettingRow";
import { useStorageInfo } from "./queries";

export function ResetSettings() {
  const { t } = useTranslation();
  const { data: info } = useStorageInfo();
  const [open, setOpen] = useState(false);
  const [deleteModels, setDeleteModels] = useState(false);
  const [busy, setBusy] = useState(false);
  const checkboxId = useId();

  const reset = async () => {
    setBusy(true);
    try {
      // On success the app restarts, so this only returns when the reset was refused.
      await storageApi.resetApp(!deleteModels);
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
      setBusy(false);
    }
  };

  return (
    <SettingsSection id="reset" title={t("settings.reset.section")}>
      <SettingRow icon={RotateCcw} title={t("settings.reset.title")} hint={t("settings.reset.hint")} labelId="reset-label">
        <Button variant="outline" className="text-destructive hover:text-destructive" onClick={() => setOpen(true)}>
          {t("settings.reset.button")}
        </Button>
      </SettingRow>
      <Dialog open={open} onOpenChange={(o) => !busy && setOpen(o)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("settings.reset.confirmTitle")}</DialogTitle>
            <DialogDescription>{t("settings.reset.confirmBody")}</DialogDescription>
          </DialogHeader>
          <div className="flex items-start gap-3 rounded-xl border p-3">
            <Checkbox
              id={checkboxId}
              checked={deleteModels}
              onCheckedChange={(v) => setDeleteModels(v === true)}
              disabled={busy}
              className="mt-0.5"
            />
            <Label htmlFor={checkboxId} className="flex-col items-start gap-0.5 font-normal leading-snug">
              <span className="font-medium">{t("settings.reset.deleteModels")}</span>
              <span className="text-xs text-muted-foreground tabular">
                {info?.models.bytes
                  ? t("settings.reset.deleteModelsHint", { size: formatBytes(info.models.bytes) })
                  : t("settings.reset.deleteModelsNone")}
              </span>
            </Label>
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setOpen(false)} disabled={busy}>
              {t("common.cancel")}
            </Button>
            <Button variant="destructive" onClick={() => void reset()} disabled={busy} className="gap-2">
              {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
              {t("settings.reset.confirm")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </SettingsSection>
  );
}
