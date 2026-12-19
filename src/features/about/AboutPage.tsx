import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "@tanstack/react-router";
import { motion } from "motion/react";
import { Bug, ChevronRight, Code2, ExternalLink, Headset, Languages, Mail, ScrollText, ShieldCheck, type LucideIcon } from "lucide-react";
import { Logo } from "@/components/Logo";
import { PageHeader } from "@/components/PageHeader";
import { api, openExternal } from "@/lib/api";
import { brand, brandLinks, brandText } from "@/lib/brand";
import { formatNumber } from "@/lib/format";
import { ThirdPartyDialog } from "./ThirdPartyDialog";

const linkClass =
  "group flex w-full items-center gap-3 rounded-xl px-4 py-3 text-start transition-colors hover:bg-muted/60 focus-visible:bg-muted/60 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50";

interface ExternalItem {
  icon: LucideIcon;
  label: string;
  url: string;
}

export function AboutPage() {
  const { t, i18n } = useTranslation();
  const { data: info } = useQuery({ queryKey: ["appInfo"], queryFn: api.appInfo });
  const [licensesOpen, setLicensesOpen] = useState(false);
  const lang = i18n.language;

  // Everything below comes from /branding/branding.json; an empty URL hides its link.
  const publisher = brandText("publisherFull", lang);
  const external: ExternalItem[] = [
    { icon: Code2, label: t("about.links.source"), url: brandLinks.repo },
    { icon: Bug, label: t("about.links.issues"), url: brandLinks.issues },
    { icon: Languages, label: t("about.links.translate"), url: brandLinks.translate },
    { icon: brandLinks.contact.startsWith("mailto:") ? Mail : Headset, label: t("about.links.contact"), url: brandLinks.contact },
  ].filter((l) => l.url);

  return (
    <>
      <PageHeader title={t("about.title")} />

      <motion.section
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.35, ease: "easeOut" }}
        aria-labelledby="about-name"
        className="relative overflow-hidden rounded-3xl border bg-card p-8 shadow-soft sm:p-10"
      >
        <div aria-hidden className="pointer-events-none absolute -end-24 -top-24 size-72 rounded-full bg-brand/10 blur-3xl" />
        <div className="relative flex flex-col items-center gap-6 text-center sm:flex-row sm:text-start">
          <Logo className="size-28 shrink-0" title={brand.appName} />
          <div className="min-w-0">
            {/* The name is never translated. */}
            <h2 id="about-name" translate="no" lang="en" className="text-3xl font-semibold tracking-tight">
              {brand.appName}
            </h2>
            <p className="mt-1 text-lg text-muted-foreground text-balance">{t("about.tagline")}</p>
          </div>
        </div>

        <div className="relative mt-8 border-t pt-6">
          <h3 className="font-semibold">{t("about.whyTitle")}</h3>
          <p className="mt-2 max-w-prose leading-relaxed text-pretty text-foreground/90">{t("about.whyBody")}</p>
        </div>

        <div className="relative mt-6 space-y-1.5 border-t pt-6 text-sm">
          {publisher && <p className="max-w-prose leading-relaxed text-pretty">{t("about.developedBy", { publisher })}</p>}
          {/* Version, copyright, then the license. LTR runs are isolated so the line reads right in RTL. */}
          <p className="text-muted-foreground">
            <span className="whitespace-nowrap">
              {t("about.versionLabel")}{" "}
              <bdi dir="ltr" className="tabular font-medium text-foreground" translate="no">
                {info?.version ?? "…"}
              </bdi>
            </span>
            <span aria-hidden> · </span>
            <span className="sr-only">. </span>
            <bdi dir="ltr" className="tabular">
              ©&nbsp;{formatNumber(new Date().getFullYear(), { useGrouping: false })}
            </bdi>{" "}
            {t("about.copyright", { holder: brandText("copyrightHolder", lang) })}{" "}
            {t("about.license", { license: brand.license })}
          </p>
        </div>
      </motion.section>

      <section aria-labelledby="about-links" className="mt-6 rounded-2xl border bg-card p-3 shadow-soft">
        <h3 id="about-links" className="px-4 pt-2 pb-1 text-sm font-semibold tracking-wide text-muted-foreground uppercase">
          {t("about.linksTitle")}
        </h3>
        <ul className="grid gap-x-3 md:grid-cols-2">
          {external.map(({ icon: Icon, label, url }) => (
            <li key={label}>
              <button type="button" className={linkClass} onClick={() => void openExternal(url)}>
                <Icon className="size-5 shrink-0 text-brand" aria-hidden />
                <span className="flex-1 font-medium">{label}</span>
                <ExternalLink className="size-4 text-muted-foreground" aria-hidden />
                <span className="sr-only">{url.startsWith("mailto:") ? t("about.opensInMail") : t("about.opensInBrowser")}</span>
              </button>
            </li>
          ))}
          <li>
            <button type="button" className={linkClass} onClick={() => setLicensesOpen(true)} aria-haspopup="dialog">
              <ScrollText className="size-5 shrink-0 text-brand" aria-hidden />
              <span className="flex-1 font-medium">{t("about.links.licenses")}</span>
              <ChevronRight className="size-4 text-muted-foreground flip-rtl" aria-hidden />
            </button>
          </li>
          <li>
            <Link to="/privacy" className={linkClass}>
              <ShieldCheck className="size-5 shrink-0 text-brand" aria-hidden />
              <span className="flex-1 font-medium">{t("nav.privacy")}</span>
              <ChevronRight className="size-4 text-muted-foreground flip-rtl" aria-hidden />
            </Link>
          </li>
        </ul>
      </section>

      <ThirdPartyDialog open={licensesOpen} onOpenChange={setLicensesOpen} />
    </>
  );
}
