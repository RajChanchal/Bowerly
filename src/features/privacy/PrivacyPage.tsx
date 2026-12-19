import { useTranslation } from "react-i18next";
import { Link } from "@tanstack/react-router";
import { Settings2 } from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { Markdown } from "@/components/Markdown";
import { ContentNotice } from "@/components/ContentNotice";
import { buttonVariants } from "@/components/ui/button";
import { getContent } from "@/lib/content";
import { cn } from "@/lib/utils";

export function PrivacyPage() {
  const { t, i18n } = useTranslation();
  const content = getContent("privacy", i18n.language);
  // The Markdown carries its own "# Privacy Policy" heading; the page header has the same title.
  const body = content.markdown.replace(/^#\s+.*\n/, "");

  return (
    <>
      <PageHeader
        title={t("privacy.title")}
        subtitle={t("privacy.subtitle")}
        actions={
          <Link to="/settings" className={cn(buttonVariants({ variant: "outline" }), "gap-2")}>
            <Settings2 className="size-4" aria-hidden />
            {t("privacy.manage")}
          </Link>
        }
      />
      <ContentNotice content={content} />
      <article className="rounded-2xl border bg-card px-6 py-4 shadow-soft sm:px-10 sm:py-6">
        <Markdown lang={content.lang}>{body}</Markdown>
      </article>
    </>
  );
}
