import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "motion/react";
import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import { Logo } from "@/components/Logo";
import { Button } from "@/components/ui/button";
import { useDirection } from "@/hooks/useDirection";
import { cn } from "@/lib/utils";
import { STEPS, useWizard, type Step } from "./store";
import { useCatalog } from "./queries";
import { LanguageStep } from "./steps/LanguageStep";
import { WelcomeStep } from "./steps/WelcomeStep";
import { DeviceStep } from "./steps/DeviceStep";
import { ModelStep } from "./steps/ModelStep";
import { DownloadStep } from "./steps/DownloadStep";
import { ReadyStep } from "./steps/ReadyStep";

const VIEWS: Record<Step, () => React.JSX.Element | null> = {
  language: LanguageStep,
  welcome: WelcomeStep,
  device: DeviceStep,
  model: ModelStep,
  download: DownloadStep,
  ready: ReadyStep,
};

/** First-run setup. Blocks the main app until finished (settings.setupComplete). */
export function SetupWizard() {
  const { t } = useTranslation();
  const dir = useDirection();
  const { index, direction, next, back, modelId } = useWizard();
  const { data: catalog } = useCatalog();
  const step = STEPS[index]!;
  const View = VIEWS[step];

  // Steps with their own primary action hide the footer's Continue.
  const ownAction = step === "download" || step === "ready";
  const selected = catalog?.models.find((m) => m.id === modelId);
  const canContinue = step !== "model" || !!selected;
  const offset = 28 * direction * (dir === "rtl" ? -1 : 1);

  return (
    <div className="relative flex h-full flex-col overflow-y-auto">
      <div
        aria-hidden
        className="pointer-events-none fixed inset-0 -z-10 bg-[radial-gradient(50rem_28rem_at_50%_-10%,color-mix(in_oklch,var(--brand)_16%,transparent),transparent)]"
      />
      <header className="mx-auto flex w-full max-w-4xl items-center gap-3 px-6 pt-8">
        <Logo className="size-9" />
        <span translate="no" className="text-lg font-semibold tracking-tight text-brand-ink">
          {t("app.name")}
        </span>
        <span className="ms-auto text-sm text-muted-foreground tabular">
          {t("setup.stepOf", { current: index + 1, total: STEPS.length })}
        </span>
      </header>

      <nav aria-label={t("setup.stepsLabel")} className="mx-auto mt-6 w-full max-w-4xl px-6">
        <ol className="flex items-center gap-2">
          {STEPS.map((s, i) => (
            <li key={s} className="flex flex-1 flex-col gap-2" aria-current={i === index ? "step" : undefined}>
              <span className="h-1.5 overflow-hidden rounded-full bg-muted">
                <motion.span
                  className="block h-full rounded-full bg-brand"
                  initial={false}
                  animate={{ width: i < index ? "100%" : i === index ? "50%" : "0%" }}
                  transition={{ duration: 0.35, ease: "easeOut" }}
                />
              </span>
              <span
                className={cn(
                  "hidden items-center gap-1 text-xs sm:flex",
                  i === index ? "font-semibold text-foreground" : "text-muted-foreground",
                )}
              >
                {i < index && <Check className="size-3 text-brand" aria-hidden />}
                {t(`setup.steps.${s}`)}
              </span>
            </li>
          ))}
        </ol>
      </nav>

      <main className="mx-auto w-full max-w-4xl flex-1 px-6 py-8">
        <AnimatePresence mode="wait" initial={false}>
          <motion.section
            key={step}
            initial={{ opacity: 0, x: offset }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -offset }}
            transition={{ duration: 0.25, ease: "easeOut" }}
          >
            <View />
          </motion.section>
        </AnimatePresence>
      </main>

      <footer className="glass sticky bottom-0 border-t">
        <div className="mx-auto flex w-full max-w-4xl items-center justify-between gap-3 px-6 py-4">
          <Button variant="ghost" onClick={back} disabled={index === 0} className={cn("gap-2", index === 0 && "invisible")}>
            <ArrowLeft className="size-4 flip-rtl" aria-hidden />
            {t("common.back")}
          </Button>
          {!ownAction && (
            <Button size="lg" onClick={next} disabled={!canContinue} className="gap-2">
              {t("common.continue")}
              <ArrowRight className="size-4 flip-rtl" aria-hidden />
            </Button>
          )}
        </div>
      </footer>
    </div>
  );
}
