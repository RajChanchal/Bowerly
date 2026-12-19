import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { Monitor, Sun, Moon, Languages, Palette, AlertTriangle } from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { LANGUAGES, getLanguage } from "@/i18n";
import { useSettings } from "@/stores/settings";
import type { Settings, ThemePref } from "@/lib/api";
import { cn } from "@/lib/utils";
import { SettingRow, SettingsSection } from "./SettingRow";
import { SortingSettings } from "./SortingSettings";
import { PrivacySettings } from "./PrivacySettings";
import { ModelSettings } from "./ModelSettings";
import { StorageSettings } from "./StorageSettings";
import { FaceSettings, HistorySettings } from "./DataSettings";
import { ResetSettings } from "./ResetSettings";

export function SettingsPage() {
  const { t, i18n } = useTranslation();
  const { settings, update } = useSettings();
  const current = getLanguage(i18n.language);

  /** Saves and reports a failure; resolves either way (for fire-and-forget controls). */
  const save = (patch: Partial<Settings>) => update(patch).catch(() => toast.error(t("errors.settingsSave")));

  return (
    <>
      <PageHeader title={t("settings.title")} subtitle={t("settings.subtitle")} />
      <div className="flex flex-col gap-8">
        <SettingsSection id="appearance" title={t("settings.appearance")}>
          <SettingRow icon={Languages} title={t("common.language")} hint={t("settings.languageHint")} labelId="lang-label">
            <Select value={current.code} onValueChange={(language) => void save({ language })}>
              <SelectTrigger className="w-60" aria-labelledby="lang-label">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {LANGUAGES.map((l) => (
                  <SelectItem key={l.code} value={l.code}>
                    <span lang={l.code} dir={l.dir}>
                      {l.nativeName}
                    </span>
                    {l.nativeName !== l.englishName && <span className="text-muted-foreground"> · {l.englishName}</span>}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </SettingRow>
          {current.reviewStatus !== "complete" && (
            <p className="-mt-2 flex items-center gap-2 px-1 text-xs text-muted-foreground">
              <AlertTriangle className="size-3.5 text-warning" aria-hidden />
              {t("settings.translationReview")}
            </p>
          )}

          <SettingRow icon={Palette} title={t("common.theme")} hint={t("settings.themeHint")} labelId="theme-label">
            <ThemePicker value={settings.theme} onChange={(theme) => void save({ theme })} />
          </SettingRow>
        </SettingsSection>

        <SortingSettings settings={settings} save={(patch) => void save(patch)} />
        <PrivacySettings settings={settings} save={(patch) => void save(patch)} />
        <ModelSettings activeId={settings.activeModelId} save={update} />
        <StorageSettings />

        <SettingsSection id="history" title={t("settings.history")}>
          <HistorySettings />
        </SettingsSection>

        <SettingsSection id="faces" title={t("settings.faces")}>
          <FaceSettings />
        </SettingsSection>

        <ResetSettings />
      </div>
    </>
  );
}

function ThemePicker({ value, onChange }: { value: ThemePref; onChange: (v: ThemePref) => void }) {
  const { t } = useTranslation();
  const options: [ThemePref, typeof Sun][] = [
    ["system", Monitor],
    ["light", Sun],
    ["dark", Moon],
  ];
  return (
    <RadioGroupPrimitive.Root
      value={value}
      onValueChange={(v) => onChange(v as ThemePref)}
      orientation="horizontal"
      aria-labelledby="theme-label"
      className="inline-flex rounded-xl border bg-muted p-1"
    >
      {options.map(([opt, Icon]) => (
        <RadioGroupPrimitive.Item
          key={opt}
          value={opt}
          className={cn(
            "inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-sm font-medium text-muted-foreground transition-colors",
            "hover:text-foreground data-[state=checked]:bg-card data-[state=checked]:text-foreground data-[state=checked]:shadow-soft",
          )}
        >
          <Icon className="size-4" aria-hidden />
          {t(`theme.${opt}`)}
        </RadioGroupPrimitive.Item>
      ))}
    </RadioGroupPrimitive.Root>
  );
}

