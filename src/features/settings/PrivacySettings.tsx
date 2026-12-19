import { useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { EyeOff, FileLock2, FolderMinus, ScrollText, ShieldCheck, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Switch } from "@/components/ui/switch";
import { CategoryLabel } from "@/features/sort/CategoryLabel";
import { isTauri, PRIVACY_MODES, READABLE_TYPE_CATEGORIES, type PrivacyMode, type Settings } from "@/lib/api";
import { cn } from "@/lib/utils";
import { SettingRow, SettingsSection } from "./SettingRow";

export function PrivacySettings({ settings, save }: { settings: Settings; save: (patch: Partial<Settings>) => void }) {
  const { t } = useTranslation();
  const contentOff = settings.privacyMode === "metadataOnly";

  return (
    <SettingsSection id="privacy" title={t("settings.privacy.section")}>
      <SettingRow
        icon={ShieldCheck}
        title={t("settings.privacy.mode")}
        hint={t("settings.privacy.modeHint")}
        labelId="privacy-mode-label"
        below={
          <div className="mt-4 flex flex-col gap-3 ps-14">
            <RadioGroupPrimitive.Root
              value={settings.privacyMode}
              onValueChange={(v) => save({ privacyMode: v as PrivacyMode })}
              aria-labelledby="privacy-mode-label"
              className="grid gap-2 lg:grid-cols-3"
            >
              {PRIVACY_MODES.map((mode) => (
                <RadioGroupPrimitive.Item
                  key={mode}
                  value={mode}
                  aria-describedby={`privacy-mode-${mode}-body`}
                  className={cn(
                    "flex flex-col justify-start rounded-xl border p-3 text-start transition-colors hover:bg-muted/60",
                    "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
                    "data-[state=checked]:border-brand data-[state=checked]:bg-brand-tint",
                  )}
                >
                  <span className="block text-sm font-medium">{t(`settings.privacy.modes.${mode}`)}</span>
                  <span id={`privacy-mode-${mode}-body`} className="mt-1 block text-xs text-pretty text-muted-foreground">
                    {t(`settings.privacy.modes.${mode}Body`)}
                  </span>
                </RadioGroupPrimitive.Item>
              ))}
            </RadioGroupPrimitive.Root>
            <p className="text-xs text-pretty text-muted-foreground">{t("settings.privacy.sensitiveNote")}</p>
          </div>
        }
      />

      <SettingRow
        icon={EyeOff}
        title={t("settings.privacy.neverRead")}
        hint={t("settings.privacy.neverReadHint")}
        labelId="never-read-label"
        below={
          <div role="group" aria-labelledby="never-read-label" className="mt-4 flex flex-wrap gap-x-6 gap-y-3 ps-14">
            {READABLE_TYPE_CATEGORIES.map((id) => (
              <NeverReadBox
                key={id}
                id={id}
                // Metadata-only already reads nothing: show every box as on.
                checked={contentOff || settings.neverReadCategories.includes(id)}
                disabled={contentOff}
                onChange={(on) =>
                  save({
                    neverReadCategories: on
                      ? [...settings.neverReadCategories, id]
                      : settings.neverReadCategories.filter((c) => c !== id),
                  })
                }
              />
            ))}
          </div>
        }
      />

      <ExcludedRow excluded={settings.excluded} save={(excluded) => save({ excluded })} />

      <SettingRow
        icon={ScrollText}
        title={t("settings.privacy.logPaths")}
        hint={
          <>
            {t("settings.privacy.logPathsHint")} {t("settings.privacy.historyNote")}
          </>
        }
        labelId="log-paths-label"
      >
        <Switch checked={settings.logFilePaths} onCheckedChange={(logFilePaths) => save({ logFilePaths })} aria-labelledby="log-paths-label" />
      </SettingRow>
    </SettingsSection>
  );
}

function NeverReadBox({ id, checked, disabled, onChange }: { id: string; checked: boolean; disabled: boolean; onChange: (on: boolean) => void }) {
  // One label around both: the whole row is the hit target.
  return (
    <label className={cn("flex items-center gap-2 text-sm", disabled ? "text-muted-foreground" : "cursor-pointer")}>
      <Checkbox checked={checked} disabled={disabled} onCheckedChange={(v) => onChange(v === true)} />
      <CategoryLabel id={id} />
    </label>
  );
}

function ExcludedRow({ excluded, save }: { excluded: string[]; save: (next: string[]) => void }) {
  const { t } = useTranslation();
  const inputId = useId();
  const [draft, setDraft] = useState("");
  const add = (entries: string[]) => {
    const next = [...excluded];
    for (const e of entries.map((x) => x.trim()).filter(Boolean)) if (!next.includes(e)) next.push(e);
    if (next.length !== excluded.length) save(next);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    add([draft]);
    setDraft("");
  };
  const pick = async (directory: boolean) => {
    if (!isTauri()) return;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory, multiple: true });
    if (picked) add(Array.isArray(picked) ? picked : [picked]);
  };

  return (
    <SettingRow
      icon={FolderMinus}
      title={t("settings.privacy.excluded")}
      hint={t("settings.privacy.excludedHint")}
      labelId="excluded-label"
      below={
        <div className="mt-4 flex flex-col gap-3 ps-14">
          <form onSubmit={submit} className="flex flex-wrap items-center gap-2">
            <label htmlFor={inputId} className="sr-only">
              {t("settings.privacy.patternLabel")}
            </label>
            <input
              id={inputId}
              name="exclude-pattern"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder={t("settings.privacy.patternPlaceholder")}
              autoComplete="off"
              spellCheck={false}
              // Typed paths and patterns pick their own direction; the empty placeholder follows the page.
              dir={draft ? "auto" : undefined}
              className="h-9 w-full rounded-lg border border-input bg-transparent px-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 sm:w-56"
            />
            <Button type="submit" variant="outline" disabled={!draft.trim()}>
              {t("settings.privacy.add")}
            </Button>
            <Button type="button" variant="outline" disabled={!isTauri()} onClick={() => void pick(true)}>
              {t("settings.privacy.addFolder")}
            </Button>
            <Button type="button" variant="outline" disabled={!isTauri()} onClick={() => void pick(false)}>
              {t("settings.privacy.addFile")}
            </Button>
          </form>
          {excluded.length === 0 ? (
            <p className="text-sm text-muted-foreground">{t("settings.privacy.excludedEmpty")}</p>
          ) : (
            <ul aria-labelledby="excluded-label" className="flex flex-col divide-y rounded-xl border">
              {excluded.map((entry) => (
                <li key={entry} className="flex min-w-0 items-center gap-2 px-3 py-1.5">
                  <FileLock2 className="size-4 shrink-0 text-muted-foreground" aria-hidden />
                  <bdi dir="ltr" translate="no" className="min-w-0 flex-1 truncate font-mono text-xs" title={entry}>
                    {entry}
                  </bdi>
                  <Button
                    variant="ghost"
                    size="icon"
                    className="size-8 shrink-0"
                    aria-label={t("settings.privacy.remove", { entry })}
                    onClick={() => save(excluded.filter((e) => e !== entry))}
                  >
                    <X className="size-4" aria-hidden />
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>
      }
    />
  );
}
