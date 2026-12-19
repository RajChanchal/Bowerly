import { useTranslation } from "react-i18next";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Markdown } from "@/components/Markdown";
import { getContent } from "@/lib/content";
import type { ReactNode } from "react";

export function PrivacyDialog({ children }: { children: ReactNode }) {
  const { t, i18n } = useTranslation();
  const { markdown, lang } = getContent("privacy", i18n.language);
  return (
    <Dialog>
      <DialogTrigger asChild>{children}</DialogTrigger>
      <DialogContent className="max-h-[85vh] overflow-y-auto overscroll-contain sm:max-w-3xl">
        <DialogTitle className="sr-only">{t("privacy.title")}</DialogTitle>
        <Markdown lang={lang}>{markdown}</Markdown>
      </DialogContent>
    </Dialog>
  );
}
