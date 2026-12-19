import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Copy, FolderPen, FolderTree, Gauge, Target } from "lucide-react";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { formatNumber, formatPercent } from "@/lib/format";
import type { DuplicateDefault, Settings } from "@/lib/api";
import { LANGUAGES } from "@/i18n";
import { SettingRow, SettingsSection } from "./SettingRow";

/** Select value for "same as the app" (Radix Select can't hold null). */
const APP_LANGUAGE = "app";
const CONCURRENCY = [1, 2, 3, 4, 6, 8];
/** Confidence slider range, in percent. Outside it, nearly everything (or nothing) needs review. */
const MIN_CONFIDENCE = 30;
const MAX_CONFIDENCE = 90;

export function SortingSettings({ settings, save }: { settings: Settings; save: (patch: Partial<Settings>) => void }) {
  const { t } = useTranslation();
  return (
    <SettingsSection id="sorting" title={t("settings.sorting")}>
      <SettingRow icon={Copy} title={t("settings.duplicates")} hint={t("settings.duplicatesHint")} labelId="dup-label">
        <Select value={settings.duplicateDefault} onValueChange={(v) => save({ duplicateDefault: v as DuplicateDefault })}>
          <SelectTrigger className="w-60" aria-labelledby="dup-label">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(["ask", "duplicatesFolder", "rename"] as DuplicateDefault[]).map((v) => (
              <SelectItem key={v} value={v}>
                {t(`settings.duplicateOption.${v}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </SettingRow>

      <SettingRow icon={FolderPen} title={t("settings.folderLanguage")} hint={t("settings.folderLanguageHint")} labelId="folder-lang-label">
        <Select value={settings.folderLanguage ?? APP_LANGUAGE} onValueChange={(v) => save({ folderLanguage: v === APP_LANGUAGE ? null : v })}>
          <SelectTrigger className="w-60" aria-labelledby="folder-lang-label">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={APP_LANGUAGE}>{t("settings.folderLanguageApp")}</SelectItem>
            {LANGUAGES.map((l) => (
              <SelectItem key={l.code} value={l.code}>
                <bdi>{l.nativeName}</bdi>
                {l.nativeName !== l.englishName && <span className="text-muted-foreground"> · {l.englishName}</span>}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </SettingRow>

      <SettingRow icon={FolderTree} title={t("settings.subfolders")} hint={t("settings.subfoldersHint")} labelId="subfolders-label">
        <Switch
          checked={settings.includeSubfolders}
          onCheckedChange={(includeSubfolders) => save({ includeSubfolders })}
          aria-labelledby="subfolders-label"
        />
      </SettingRow>

      <SettingRow icon={Gauge} title={t("settings.concurrency")} hint={t("settings.concurrencyHint")} labelId="concurrency-label">
        <Select value={String(settings.concurrency)} onValueChange={(v) => save({ concurrency: Number(v) })}>
          <SelectTrigger className="w-60" aria-labelledby="concurrency-label">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {[...new Set([...CONCURRENCY, settings.concurrency])]
              .sort((a, b) => a - b)
              .map((n) => (
                <SelectItem key={n} value={String(n)}>
                  <span className="tabular">{t("settings.concurrencyValue", { count: n, n: formatNumber(n) })}</span>
                  {n === 2 && <span className="text-muted-foreground"> · {t("settings.default")}</span>}
                </SelectItem>
              ))}
          </SelectContent>
        </Select>
      </SettingRow>

      {/* Keyed so a saved (or reverted) value resets the draft. */}
      <ConfidenceRow key={settings.confidenceThreshold} value={settings.confidenceThreshold} onCommit={(confidenceThreshold) => save({ confidenceThreshold })} />
    </SettingsSection>
  );
}

function ConfidenceRow({ value, onCommit }: { value: number; onCommit: (v: number) => void }) {
  const { t } = useTranslation();
  const clamp = (v: number) => Math.min(MAX_CONFIDENCE, Math.max(MIN_CONFIDENCE, Math.round(v * 100)));
  // Local while dragging; saved once on release.
  const [draft, setDraft] = useState(() => clamp(value));

  return (
    <SettingRow
      icon={Target}
      title={t("settings.confidence")}
      hint={t("settings.confidenceHint")}
      labelId="confidence-label"
      below={
        <div className="mt-4 flex items-center gap-4 ps-14">
          <span className="text-xs text-muted-foreground">{t("settings.confidenceFewer")}</span>
          <Slider
            min={MIN_CONFIDENCE}
            max={MAX_CONFIDENCE}
            step={5}
            value={[draft]}
            onValueChange={([v]) => setDraft(v!)}
            onValueCommit={([v]) => onCommit(v! / 100)}
            aria-labelledby="confidence-label"
            thumbLabel={t("settings.confidence")}
            thumbValueText={formatPercent(draft / 100)}
            className="max-w-md flex-1"
          />
          <span className="text-xs text-muted-foreground">{t("settings.confidenceMore")}</span>
        </div>
      }
    >
      <output className="min-w-14 text-end text-lg font-semibold tabular" aria-hidden>
        {formatPercent(draft / 100)}
      </output>
    </SettingRow>
  );
}
