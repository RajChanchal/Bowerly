import { useTranslation } from "react-i18next";
import { Languages } from "lucide-react";
import type { Content } from "@/lib/content";

/** Says when a long-form page is still waiting for a native-speaker review, or isn't translated yet. */
export function ContentNotice({ content }: { content: Content }) {
  const { t, i18n } = useTranslation();
  const fallback = content.lang !== i18n.language;
  if (!fallback && !content.needsNativeReview) return null;
  return (
    <p className="mb-6 flex items-start gap-2.5 rounded-xl border border-warning/40 bg-warning/10 px-4 py-3 text-sm text-pretty">
      <Languages className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
      {fallback ? t("content.notTranslated") : t("content.needsReview")}
    </p>
  );
}
