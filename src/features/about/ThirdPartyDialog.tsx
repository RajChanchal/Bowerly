import { useDeferredValue, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Tabs as TabsPrimitive } from "radix-ui";
import { CheckCircle2, ExternalLink, Search } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { aboutApi, openExternal } from "@/lib/api";
import { formatNumber } from "@/lib/format";

/** One row of the list. `via` = the package that brings it in. */
interface Entry {
  name: string;
  version?: string;
  via?: string;
  license: string;
  url?: string;
  /** A downloadable model that is on this device. */
  installed?: boolean;
}

interface Generated {
  bundled: { name: string; via: string; license: string; url: string }[];
  rust: { name: string; version: string; license: string; url: string }[];
  js: { name: string; version: string; license: string; url: string }[];
}

type Tab = "models" | "bundled" | "rust" | "js";
const TABS: Tab[] = ["models", "bundled", "rust", "js"];

// Generated at build time by scripts/gen-licenses.mjs; loaded only when the dialog opens.
const loadGenerated = () => import("@/generated/third-party.json").then((m) => m.default as Generated);

export function ThirdPartyDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>("models");
  const [query, setQuery] = useState("");
  const needle = useDeferredValue(query.trim().toLowerCase());
  const generated = useQuery({ queryKey: ["thirdParty"], queryFn: loadGenerated, enabled: open, staleTime: Infinity });
  const models = useQuery({ queryKey: ["thirdPartyModels"], queryFn: aboutApi.thirdPartyModels, enabled: open });

  const lists = useMemo((): Record<Tab, Entry[] | undefined> => {
    const g = generated.data;
    return {
      models: models.data?.map((m) => ({
        name: m.name,
        license: m.license.id,
        url: m.license.url,
        installed: m.installed,
      })),
      bundled: g?.bundled,
      rust: g?.rust,
      js: g?.js,
    };
  }, [generated.data, models.data]);

  const shown = (lists[tab] ?? []).filter((e) => !needle || `${e.name} ${e.license}`.toLowerCase().includes(needle));
  const loading = tab === "models" ? models.isLoading : generated.isLoading;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex h-[85vh] max-h-[52rem] flex-col gap-4 sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("about.licenses.title")}</DialogTitle>
          <DialogDescription>{t("about.licenses.body")}</DialogDescription>
        </DialogHeader>

        <TabsPrimitive.Root value={tab} onValueChange={(v) => setTab(v as Tab)} className="flex min-h-0 flex-1 flex-col gap-3">
          <TabsPrimitive.List aria-label={t("about.licenses.title")} className="inline-flex flex-wrap gap-1 self-start rounded-xl border bg-muted p-1">
            {TABS.map((k) => (
              <TabsPrimitive.Trigger
                key={k}
                value={k}
                className="inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 data-[state=active]:bg-card data-[state=active]:text-foreground data-[state=active]:shadow-soft"
              >
                {t(`about.licenses.tabs.${k}`)}
                {lists[k] && <span className="text-xs tabular opacity-70">{formatNumber(lists[k].length)}</span>}
              </TabsPrimitive.Trigger>
            ))}
          </TabsPrimitive.List>

          <div className="relative">
            <Search className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
            <input
              type="search"
              name="license-search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("about.licenses.search")}
              aria-label={t("about.licenses.search")}
              autoComplete="off"
              spellCheck={false}
              className="h-9 w-full rounded-lg border border-input bg-card ps-8 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
            />
          </div>

          {TABS.map((k) => (
            <TabsPrimitive.Content key={k} value={k} className="min-h-0 flex-1 overflow-y-auto overscroll-contain rounded-xl border focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50">
              {loading ? (
                <div className="space-y-2 p-3">
                  {Array.from({ length: 6 }, (_, i) => (
                    <Skeleton key={i} className="h-10" />
                  ))}
                </div>
              ) : generated.isError && k !== "models" ? (
                <p className="p-4 text-sm text-muted-foreground">{t("errors.generic")}</p>
              ) : shown.length === 0 ? (
                <p className="p-4 text-sm text-muted-foreground">{t("about.licenses.noMatches")}</p>
              ) : (
                <ul className="divide-y">
                  {shown.map((e) => (
                    <li key={`${e.name}@${e.version ?? e.via ?? ""}`} className="flex items-center gap-3 px-4 py-2.5 text-sm [contain-intrinsic-size:auto_3.5rem] [content-visibility:auto]">
                      <div className="min-w-0 flex-1">
                        <p className="truncate font-medium" dir="auto" translate="no">
                          {e.name}
                          {e.version && <span className="ms-1.5 font-normal text-muted-foreground tabular" dir="ltr">{e.version}</span>}
                        </p>
                        <p className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
                          <bdi>{e.license}</bdi>
                          {e.via && <span>{t("about.licenses.via", { pkg: e.via })}</span>}
                          {e.installed && (
                            <span className="inline-flex items-center gap-1 font-medium text-success">
                              <CheckCircle2 className="size-3" aria-hidden />
                              {t("about.licenses.installed")}
                            </span>
                          )}
                        </p>
                      </div>
                      {e.url && (
                        <button
                          type="button"
                          onClick={() => void openExternal(e.url!)}
                          className="grid size-8 shrink-0 place-items-center rounded-lg text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                          aria-label={t("about.licenses.open", { name: e.name })}
                        >
                          <ExternalLink className="size-4" aria-hidden />
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </TabsPrimitive.Content>
          ))}
        </TabsPrimitive.Root>
      </DialogContent>
    </Dialog>
  );
}
