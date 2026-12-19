import { useTranslation } from "react-i18next";
import { ArrowDownWideNarrow, GalleryHorizontalEnd, ShieldCheck, Cpu, CloudOff, EyeOff, Download } from "lucide-react";
import { Logo } from "@/components/Logo";
import { Button } from "@/components/ui/button";
import { PrivacyDialog } from "../PrivacyDialog";

export function WelcomeStep() {
  const { t } = useTranslation();
  const privacy = [
    [Cpu, "onDevice"],
    [CloudOff, "noUpload"],
    [EyeOff, "noTelemetry"],
    [Download, "network"],
  ] as const;

  return (
    <>
      <div className="mb-6 flex items-center gap-4">
        <Logo className="size-16 shrink-0" />
        <div>
          <h2 className="text-2xl font-semibold tracking-tight text-balance">{t("setup.welcome.title")}</h2>
          <p className="mt-1 text-muted-foreground text-pretty">{t("setup.welcome.body")}</p>
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        {(
          [
            [ArrowDownWideNarrow, "sort"],
            [GalleryHorizontalEnd, "showcase"],
          ] as const
        ).map(([Icon, key]) => (
          <div key={key} className="rounded-2xl border bg-card p-4 shadow-soft">
            <div className="flex items-center gap-2.5 font-semibold">
              <span className="grid size-8 place-items-center rounded-lg bg-brand-tint text-brand">
                <Icon className="size-4" aria-hidden />
              </span>
              {t(`setup.welcome.${key}Title`)}
            </div>
            <p className="mt-2 text-sm text-muted-foreground">{t(`setup.welcome.${key}Body`)}</p>
          </div>
        ))}
      </div>

      <section className="mt-4 rounded-2xl border border-success/30 bg-success/8 p-5">
        <h3 className="flex items-center gap-2 font-semibold">
          <ShieldCheck className="size-5 text-success" aria-hidden />
          {t("setup.welcome.privacyTitle")}
        </h3>
        <ul className="mt-3 grid gap-2.5 sm:grid-cols-2">
          {privacy.map(([Icon, key]) => (
            <li key={key} className="flex items-start gap-2.5 text-sm">
              <Icon className="mt-0.5 size-4 shrink-0 text-success" aria-hidden />
              {t(`setup.welcome.${key}`)}
            </li>
          ))}
        </ul>
        <p className="mt-3 text-sm text-pretty">{t("setup.welcome.readsParts")}</p>
        <PrivacyDialog>
          <Button variant="link" className="mt-2 h-auto px-0 text-brand">
            {t("setup.welcome.readPolicy")}
          </Button>
        </PrivacyDialog>
      </section>
    </>
  );
}
