import { useTranslation } from "react-i18next";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { Check, AlertTriangle } from "lucide-react";
import { LANGUAGES, getLanguage } from "@/i18n";
import { useSettings } from "@/stores/settings";
import { cn } from "@/lib/utils";
import { StepHeading } from "../StepHeading";

export function LanguageStep() {
  const { t, i18n } = useTranslation();
  const update = useSettings((s) => s.update);
  const current = getLanguage(i18n.language).code;

  return (
    <>
      <StepHeading title={t("setup.language.title")} body={t("setup.language.body")} id="lang-title" />
      <RadioGroupPrimitive.Root
        value={current}
        onValueChange={(language) => void update({ language })}
        aria-labelledby="lang-title"
        className="grid gap-3 sm:grid-cols-2"
      >
        {LANGUAGES.map((l) => (
          <RadioGroupPrimitive.Item
            key={l.code}
            value={l.code}
            className={cn(
              "group relative flex min-h-28 flex-col items-start justify-center gap-1 rounded-2xl border-2 bg-card p-5 text-start shadow-soft transition-[border-color,box-shadow,background-color]",
              "hover:border-brand/40 data-[state=checked]:border-brand data-[state=checked]:bg-brand-tint/40 data-[state=checked]:shadow-lift",
            )}
          >
            <span lang={l.code} dir={l.dir} className="text-2xl font-semibold">
              {l.nativeName}
            </span>
            {l.nativeName !== l.englishName && <span className="text-sm text-muted-foreground">{l.englishName}</span>}
            {l.reviewStatus !== "complete" && (
              <span className="mt-1 inline-flex items-center gap-1 text-xs text-muted-foreground">
                <AlertTriangle className="size-3 text-warning" aria-hidden />
                {t("setup.language.needsReview")}
              </span>
            )}
            <span className="absolute end-4 top-4 grid size-6 place-items-center rounded-full border-2 border-border transition-colors group-data-[state=checked]:border-brand group-data-[state=checked]:bg-brand">
              <Check className="size-3.5 text-primary-foreground opacity-0 group-data-[state=checked]:opacity-100" aria-hidden />
            </span>
          </RadioGroupPrimitive.Item>
        ))}
      </RadioGroupPrimitive.Root>
    </>
  );
}
