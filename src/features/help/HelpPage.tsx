import { useDeferredValue, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "@tanstack/react-router";
import { ChevronDown, LifeBuoy, MessageCircleQuestion, Search, ShieldCheck } from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { Markdown } from "@/components/Markdown";
import { ContentNotice } from "@/components/ContentNotice";
import { EmptyState } from "@/components/EmptyState";
import { Button, buttonVariants } from "@/components/ui/button";
import { getContent, parseHelp, type HelpSection } from "@/lib/content";
import { openExternal } from "@/lib/api";
import { brandLinks, brandText, helpUrl } from "@/lib/brand";
import { cn } from "@/lib/utils";

/** Case- and accent-insensitive text for search (also folds Arabic-script diacritics). */
const fold = (s: string) => s.normalize("NFKD").replace(/\p{M}/gu, "").toLocaleLowerCase();

export function HelpPage() {
  const { t, i18n } = useTranslation();
  const content = getContent("help", i18n.language);
  const help = useMemo(() => parseHelp(content.markdown), [content.markdown]);
  const [query, setQuery] = useState("");
  const deferred = useDeferredValue(query);
  const needle = fold(deferred.trim());

  const sections: HelpSection[] = useMemo(() => {
    if (!needle) return help.sections;
    return help.sections
      .map((s) => ({ ...s, questions: s.questions.filter((q) => fold(`${s.title}\n${q.question}\n${q.answer}`).includes(needle)) }))
      .filter((s) => s.questions.length > 0);
  }, [help.sections, needle]);

  const jump = (id: string) => {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const el = document.getElementById(`help-${id}`);
    el?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
    el?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  };

  return (
    <>
      <PageHeader title={t("help.title")} subtitle={t("help.subtitle")} />
      <ContentNotice content={content} />
      {help.intro && (
        <div className="-mt-4 mb-6 text-muted-foreground [&_p]:text-muted-foreground">
          <Markdown lang={content.lang}>{help.intro}</Markdown>
        </div>
      )}

      <div className="relative mb-4 max-w-xl">
        <Search className="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
        <input
          type="search"
          name="help-search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("help.search")}
          aria-label={t("help.search")}
          aria-controls="help-results"
          autoComplete="off"
          spellCheck={false}
          className="h-10 w-full rounded-xl border border-input bg-card ps-9 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
        />
      </div>

      {!needle && (
        <nav aria-label={t("help.topics")} className="mb-8 flex flex-wrap gap-2">
          {help.sections.map((s) => (
            <Button key={s.id} variant="outline" size="sm" className="rounded-full" onClick={() => jump(s.id)}>
              {s.title}
            </Button>
          ))}
        </nav>
      )}

      <p className="sr-only" aria-live="polite">
        {needle ? t("help.results", { count: sections.reduce((n, s) => n + s.questions.length, 0) }) : ""}
      </p>

      <div id="help-results" className="flex flex-col gap-10">
        {needle && sections.length === 0 && (
          <EmptyState icon={MessageCircleQuestion} title={t("help.noMatches")} body={t("help.noMatchesBody")} />
        )}
        {sections.map((s) => (
          <section key={s.id} id={`help-${s.id}`} aria-labelledby={`help-${s.id}-title`} className="scroll-mt-6">
            <h2 id={`help-${s.id}-title`} tabIndex={-1} className="mb-3 text-xl font-semibold tracking-tight text-balance outline-none">
              {s.title}
            </h2>
            {s.intro && !needle && <Markdown lang={content.lang}>{s.intro}</Markdown>}
            {/* Remounted per search so matches open and closing them again works as usual. */}
            <div key={needle ? "search" : "browse"} className="divide-y overflow-hidden rounded-2xl border bg-card shadow-soft">
              {s.questions.map((q) => (
                <details key={q.id} open={needle ? true : undefined} className="group">
                  <summary className="flex cursor-pointer list-none items-center gap-3 px-5 py-4 font-medium transition-colors select-none hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none focus-visible:ring-inset [&::-webkit-details-marker]:hidden">
                    <span className="flex-1 text-pretty">{q.question}</span>
                    <ChevronDown
                      className="size-4 shrink-0 text-muted-foreground transition-transform group-open:rotate-180 motion-reduce:transition-none"
                      aria-hidden
                    />
                  </summary>
                  <div className="px-5 pb-4 [&>div>:first-child]:mt-0">
                    <Markdown lang={content.lang}>{q.answer}</Markdown>
                  </div>
                </details>
              ))}
            </div>
          </section>
        ))}
      </div>

      <aside className="mt-12 flex flex-wrap items-center gap-4 rounded-2xl border bg-brand-tint/40 p-5">
        <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-card text-brand">
          <LifeBuoy className="size-5" aria-hidden />
        </span>
        <div className="min-w-48 flex-1">
          <p className="font-medium">{t("help.stuckTitle")}</p>
          <p className="text-sm text-muted-foreground">
            {helpUrl ? t("help.stuckBody") : t("help.stuckNoLink", { publisher: brandText("publisher", i18n.language) })}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {helpUrl && (
            <Button variant="outline" onClick={() => void openExternal(helpUrl)}>
              {brandLinks.issues ? t("about.links.issues") : t("about.links.contact")}
            </Button>
          )}
          <Link to="/privacy" className={cn(buttonVariants({ variant: "ghost" }), "gap-2")}>
            <ShieldCheck className="size-4" aria-hidden />
            {t("nav.privacy")}
          </Link>
        </div>
      </aside>
    </>
  );
}
