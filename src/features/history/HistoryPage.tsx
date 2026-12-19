import { useDeferredValue, useState } from "react";
import { useTranslation } from "react-i18next";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { AnimatePresence, motion } from "motion/react";
import { ChevronDown, FolderOpen, History, Search, Undo2, Sparkles, Shapes, SearchX } from "lucide-react";
import { toast } from "sonner";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatBytes, formatDateTime, formatNumber, formatRelative } from "@/lib/format";
import { errorCode, historyApi, isTauri, type BatchStatus, type BatchSummary, type UndoTarget } from "@/lib/api";
import { cn } from "@/lib/utils";
import { CategoryLabel } from "@/features/sort/CategoryLabel";
import { BatchFiles } from "./BatchFiles";
import { UndoDialog } from "./UndoDialog";

const PAGE = 30;
const STATUSES: BatchStatus[] = ["completed", "cancelled", "interrupted", "partially_undone", "undone"];
const PERIODS = { any: 0, day: 1, week: 7, month: 30 } as const;
type Period = keyof typeof PERIODS;

export function HistoryPage() {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<string>("all");
  const [period, setPeriod] = useState<Period>("any");
  // Fixed when the filter is picked (not on every render), so the query key is stable.
  const [since, setSince] = useState<string | undefined>(undefined);
  const pickPeriod = (p: Period) => {
    setPeriod(p);
    setSince(PERIODS[p] ? new Date(Date.now() - PERIODS[p] * 86_400_000).toISOString() : undefined);
  };
  const [open, setOpen] = useState<string | null>(null);
  const [undo, setUndo] = useState<{ target: UndoTarget; label: string } | null>(null);
  const search = useDeferredValue(query.trim());
  const filtered = search !== "" || status !== "all" || period !== "any";

  const batches = useInfiniteQuery({
    queryKey: ["history", "batches", search, status, since],
    queryFn: ({ pageParam }) =>
      historyApi.list({ search, status: status === "all" ? undefined : status, since, limit: PAGE, offset: pageParam }),
    initialPageParam: 0,
    getNextPageParam: (last, all) => (last.length === PAGE ? all.length * PAGE : undefined),
  });
  const last = useQuery({ queryKey: ["history", "last"], queryFn: historyApi.lastUndoable });
  const list = batches.data?.pages.flat() ?? [];

  const header = (
    <PageHeader
      title={t("history.title")}
      subtitle={t("history.subtitle")}
      actions={
        last.data && (
          <Button variant="outline" className="gap-2" onClick={() => setUndo({ target: { type: "batch", batchId: last.data!.id }, label: last.data!.sourceFolder })}>
            <Undo2 className="size-4" aria-hidden />
            {t("history.undoLast")}
          </Button>
        )
      }
    />
  );

  if (batches.isError)
    return (
      <>
        {header}
        <EmptyState icon={History} title={t("history.errorTitle")} body={t(`errors.codes.${errorCode(batches.error)}`, { defaultValue: t("errors.generic") })} />
      </>
    );

  if (!batches.isPending && list.length === 0 && !filtered)
    return (
      <>
        {header}
        <EmptyState
          icon={History}
          title={t("history.emptyTitle")}
          body={t("history.emptyBody")}
          action={
            <Button asChild>
              <Link to="/">{t("history.sortFolder")}</Link>
            </Button>
          }
        />
      </>
    );

  return (
    <>
      {header}
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <div className="relative me-auto w-full sm:w-72">
          <Search className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
          <input
            type="search"
            name="history-search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("history.search")}
            aria-label={t("history.search")}
            autoComplete="off"
            spellCheck={false}
            className="h-9 w-full rounded-lg border border-input bg-card ps-8 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
          />
        </div>
        <Select value={status} onValueChange={setStatus}>
          <SelectTrigger className="w-44 bg-card" aria-label={t("history.filterStatus")}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">{t("history.anyStatus")}</SelectItem>
            {STATUSES.map((s) => (
              <SelectItem key={s} value={s}>
                {t(`history.status.${s}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select value={period} onValueChange={(v) => pickPeriod(v as Period)}>
          <SelectTrigger className="w-40 bg-card" aria-label={t("history.filterPeriod")}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {(Object.keys(PERIODS) as Period[]).map((p) => (
              <SelectItem key={p} value={p}>
                {t(`history.period.${p}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>

      {batches.isPending ? (
        <div className="space-y-3" aria-busy>
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-28 w-full rounded-2xl" />
          ))}
        </div>
      ) : list.length === 0 ? (
        <EmptyState icon={SearchX} title={t("history.noMatchesTitle")} body={t("history.noMatchesBody")} />
      ) : (
        <ul className="space-y-3">
          {list.map((b) => (
            <BatchCard
              key={b.id}
              batch={b}
              open={open === b.id}
              onToggle={() => setOpen(open === b.id ? null : b.id)}
              onUndo={(target, label) => setUndo({ target, label })}
            />
          ))}
        </ul>
      )}
      {batches.hasNextPage && (
        <div className="mt-4 flex justify-center">
          <Button variant="outline" onClick={() => void batches.fetchNextPage()} disabled={batches.isFetchingNextPage}>
            {t("history.loadMore")}
          </Button>
        </div>
      )}

      <UndoDialog target={undo?.target ?? null} label={undo?.label} onOpenChange={(o) => !o && setUndo(null)} />
    </>
  );
}

const STATUS_DOT: Record<BatchStatus, string> = {
  running: "bg-brand",
  completed: "bg-success",
  cancelled: "bg-warning",
  interrupted: "bg-warning",
  partially_undone: "bg-brand",
  undone: "bg-muted-foreground",
};

/** Colour is a dot only; the text stays foreground for contrast in both themes. */
export function StatusBadge({ status }: { status: BatchStatus }) {
  const { t } = useTranslation();
  return (
    <Badge variant="outline" className="gap-1.5 font-normal">
      <span className={cn("size-1.5 rounded-full", STATUS_DOT[status])} aria-hidden />
      {t(`history.status.${status}`)}
    </Badge>
  );
}

function BatchCard({
  batch: b,
  open,
  onToggle,
  onUndo,
}: {
  batch: BatchSummary;
  open: boolean;
  onToggle: () => void;
  onUndo: (target: UndoTarget, label: string) => void;
}) {
  const { t } = useTranslation();
  const panelId = `batch-${b.id}`;
  const openFolder = async () => {
    try {
      await historyApi.openFolder(b.id);
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    }
  };
  return (
    <motion.li layout="position" className="overflow-hidden rounded-2xl border bg-card shadow-soft">
      <div className="flex flex-wrap items-start gap-4 p-4 sm:p-5">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="font-semibold">
              <time dateTime={b.startedAt} title={formatDateTime(b.startedAt)}>
                {formatRelative(b.startedAt)}
              </time>
            </h2>
            <StatusBadge status={b.status} />
            {/* Showcase moves weren't sorted at all; their category chip says where they came from. */}
            {!b.categories.every((c) => c.category === "showcase") && (
              <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
                {b.modelUsed ? <Sparkles className="size-3.5" aria-hidden /> : <Shapes className="size-3.5" aria-hidden />}
                {b.modelUsed ? t("history.withAi") : t("history.byType")}
              </span>
            )}
          </div>
          <p dir="auto" className="filename mt-1 flex items-center gap-1.5 truncate text-sm text-muted-foreground" title={b.sourceFolder}>
            <FolderOpen className="size-3.5 shrink-0" aria-hidden />
            <bdi className="truncate">{b.sourceFolder}</bdi>
          </p>
          <p className="mt-1 text-sm">
            {t("history.counts", { count: b.fileCount, n: formatNumber(b.fileCount) })}
            <span className="text-muted-foreground"> · {formatBytes(b.totalSize)}</span>
            {b.undone > 0 && <span className="text-muted-foreground"> · {t("history.undoneCount", { n: formatNumber(b.undone) })}</span>}
            {b.missing > 0 && <span className="text-destructive"> · {t("history.missingCount", { n: formatNumber(b.missing) })}</span>}
          </p>
          {b.categories.length > 0 && (
            <ul className="mt-3 flex flex-wrap gap-1.5" aria-label={t("history.categoriesLabel")}>
              {b.categories.slice(0, 6).map((c) => (
                <li key={c.category} className="inline-flex items-center gap-1.5 rounded-full border bg-background/60 px-2.5 py-0.5 text-xs">
                  <CategoryLabel id={c.category} />
                  <span className="tabular font-semibold">{formatNumber(c.count)}</span>
                </li>
              ))}
              {b.categories.length > 6 && (
                <li className="px-1 text-xs text-muted-foreground">+{formatNumber(b.categories.length - 6)}</li>
              )}
            </ul>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {isTauri() && (
            <Button variant="ghost" size="sm" className="gap-1.5" onClick={() => void openFolder()}>
              <FolderOpen className="size-4" aria-hidden />
              {t("history.openFolder")}
            </Button>
          )}
          {b.moved > 0 && (
            <Button variant="outline" size="sm" className="gap-1.5" onClick={() => onUndo({ type: "batch", batchId: b.id }, b.sourceFolder)}>
              <Undo2 className="size-4" aria-hidden />
              {t("history.undoBatch")}
            </Button>
          )}
          <Button variant="ghost" size="sm" className="gap-1.5" aria-expanded={open} aria-controls={panelId} onClick={onToggle}>
            {open ? t("history.hideFiles") : t("history.showFiles")}
            <ChevronDown className={cn("size-4 transition-transform", open && "rotate-180")} aria-hidden />
          </Button>
        </div>
      </div>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            id={panelId}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.2 }}
            className="border-t bg-background/40"
          >
            <BatchFiles batchId={b.id} onUndoFile={(r) => onUndo({ type: "file", moveId: r.id }, r.fileName)} />
          </motion.div>
        )}
      </AnimatePresence>
    </motion.li>
  );
}
