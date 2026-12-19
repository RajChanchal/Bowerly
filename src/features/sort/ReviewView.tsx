import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { motion } from "motion/react";
import { CircleCheck, EyeOff, FolderOpen, LoaderCircle, MoveRight, RotateCcw, Search, Shapes, Sparkles, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { FileKindIcon } from "@/components/FileKindIcon";
import { formatBytes, formatNumber, formatPercent } from "@/lib/format";
import {
  KEEP_IN_PLACE,
  NEEDS_REVIEW,
  errorCode,
  moveApi,
  sortApi,
  type AnalysisSnapshot,
  type AnalyzedFile,
  type MoveRequest,
  type PlanSummary,
  type Resolution,
  type SkipReason,
} from "@/lib/api";
import { useSettings } from "@/stores/settings";
import { cn } from "@/lib/utils";
import { countByCategory, finalCategory, useAnalysis } from "./analysis";
import { CategoryLabel } from "./CategoryLabel";
import { folderNames, useCategoriesState, useCategoryName } from "./categoryName";
import { ConflictDialog } from "./ConflictDialog";
import { useMoves } from "./moves";

const ROW_HEIGHT = 68;

/** Dry-run plan: what would move where. Nothing on disk has changed yet. */
export function ReviewView({ snap, onStartOver, onAnalyzeAgain }: { snap: AnalysisSnapshot; onStartOver: () => void; onAnalyzeAgain: () => void }) {
  const { t } = useTranslation();
  const overrides = useAnalysis((s) => s.overrides);
  const threshold = useSettings((s) => s.settings.confidenceThreshold);
  const [filter, setFilter] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [skippedOpen, setSkippedOpen] = useState(false);
  // Discarding the plan loses the user's category changes: confirm first.
  const [pending, setPending] = useState<null | (() => void)>(null);
  const guard = (action: () => void) => () => (Object.keys(overrides).length > 0 ? setPending(() => action) : action());

  const counts = useMemo(() => countByCategory(snap.items, overrides), [snap.items, overrides]);
  const chips = useMemo(
    () => [...counts.entries()].sort((a, b) => (a[0] === NEEDS_REVIEW ? -1 : b[0] === NEEDS_REVIEW ? 1 : b[1] - a[1])),
    [counts],
  );
  const reviewCount = counts.get(NEEDS_REVIEW) ?? 0;
  const skippedTotal = Object.values(snap.skippedCounts).reduce((a, b) => a + (b ?? 0), 0);
  const changedCount = Object.keys(overrides).length;

  const visible = useMemo(() => {
    const q = query.trim().toLocaleLowerCase();
    return snap.items.filter(
      (it) => (!filter || finalCategory(it, overrides) === filter) && (!q || it.relPath.toLocaleLowerCase().includes(q)),
    );
  }, [snap.items, overrides, filter, query]);

  const stopped = snap.state === "cancelled";
  const toMove = snap.items.length - (counts.get(KEEP_IN_PLACE) ?? 0);

  // Move: plan (dry run on disk) → conflict dialog if needed → start.
  const { data: categories } = useQuery({ queryKey: ["categories"], queryFn: sortApi.categories, staleTime: Infinity });
  const customNames = useCategoriesState().data?.names;
  const [planning, setPlanning] = useState(false);
  const [plan, setPlan] = useState<{ summary: PlanSummary; request: MoveRequest } | null>(null);
  const request = (): MoveRequest => ({
    jobId: snap.jobId,
    overrides,
    folderNames: folderNames(
      (categories ?? []).map((c) => c.id),
      useSettings.getState().settings.folderLanguage,
      customNames,
    ),
    resolutions: {},
    defaultResolution: null,
  });
  const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
  const start = async (req: MoveRequest) => {
    try {
      useMoves.getState().adopt(await moveApi.start(req));
      setPlan(null);
    } catch (e) {
      if (errorCode(e) === "unresolvedConflicts") {
        // The disk changed since the dialog was shown: ask again.
        setPlan({ summary: await moveApi.plan(req), request: req });
      } else fail(e);
    }
  };
  const beginMove = async () => {
    setPlanning(true);
    try {
      const req = request();
      const summary = await moveApi.plan(req);
      if (summary.unresolved > 0) setPlan({ summary, request: req });
      else if (summary.moves === 0) toast.info(t("sort.review.nothingToMove"));
      else await start(req);
    } catch (e) {
      fail(e);
    } finally {
      setPlanning(false);
    }
  };
  const resolve = async (resolutions: Record<number, Resolution>, rest: Resolution | null) => {
    if (!plan) return;
    setPlanning(true);
    await start({ ...plan.request, resolutions, defaultResolution: rest });
    setPlanning(false);
  };

  return (
    <motion.section initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} aria-labelledby="review-title" className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h2 id="review-title" className="flex items-center gap-2 text-xl font-semibold">
            <CircleCheck className="size-5 text-success" aria-hidden />
            {t("sort.review.title")}
          </h2>
          <p className="mt-1 text-sm text-muted-foreground text-pretty">{t("sort.review.subtitle")}</p>
          {!snap.useAi && (
            <p className="mt-1 inline-flex items-center gap-1.5 text-xs text-muted-foreground">
              <Shapes className="size-3.5" aria-hidden />
              {t("sort.review.byTypeNote")}
            </p>
          )}
          <p dir="auto" className="filename mt-1 flex items-center gap-1.5 truncate text-xs text-muted-foreground" title={snap.folder}>
            <FolderOpen className="size-3.5 shrink-0" aria-hidden />
            {snap.folder}
          </p>
        </div>
      </div>

      {stopped && (
        <p role="note" className="flex items-start gap-2 rounded-xl border border-warning/40 bg-warning/10 p-3 text-sm">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
          {t("sort.review.stoppedNote", { done: formatNumber(snap.items.length), total: formatNumber(snap.total), count: snap.total })}
        </p>
      )}

      {/* Stats */}
      <dl className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Stat label={t("sort.review.stats.files")} value={formatNumber(snap.items.length)} />
        <Stat label={t("sort.review.stats.categories")} value={formatNumber([...counts.keys()].filter((c) => c !== NEEDS_REVIEW && c !== KEEP_IN_PLACE).length)} />
        <Stat
          label={t("sort.review.stats.review")}
          value={formatNumber(reviewCount)}
          tone={reviewCount > 0 ? "warning" : undefined}
          onClick={reviewCount > 0 ? () => setFilter(NEEDS_REVIEW) : undefined}
        />
        <Stat
          label={t("sort.review.stats.skipped")}
          value={formatNumber(skippedTotal)}
          onClick={skippedTotal > 0 ? () => setSkippedOpen(true) : undefined}
        />
      </dl>

      {snap.items.length === 0 ? (
        <div className="rounded-2xl border border-dashed bg-card/50 px-6 py-12 text-center text-sm text-muted-foreground">
          {t("sort.review.empty")}
        </div>
      ) : (
        <div className="rounded-2xl border bg-card shadow-soft">
          {/* Filters */}
          <div className="flex flex-wrap items-center gap-2 border-b p-3">
            <div className="relative me-auto w-full sm:w-56">
              <Search className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
              <input
                type="search"
                name="search"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={t("sort.review.search")}
                aria-label={t("sort.review.search")}
                autoComplete="off"
                spellCheck={false}
                className="h-9 w-full rounded-lg border border-input bg-transparent ps-8 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
              />
            </div>
            <div role="group" aria-label={t("sort.review.filterLabel")} className="flex flex-wrap gap-1.5">
              <FilterChip active={filter === null} onClick={() => setFilter(null)} count={snap.items.length}>
                {t("sort.review.filterAll")}
              </FilterChip>
              {chips.map(([id, n]) => (
                <FilterChip key={id} active={filter === id} onClick={() => setFilter(filter === id ? null : id)} count={n}>
                  <CategoryLabel id={id} />
                </FilterChip>
              ))}
            </div>
          </div>
          <FileList items={visible} threshold={threshold} />
        </div>
      )}

      {/* Actions */}
      <div className="sticky bottom-0 z-10 -mx-1 flex flex-wrap items-center justify-between gap-3 rounded-2xl border bg-background/85 p-3 shadow-lift backdrop-blur">
        <div className="flex flex-wrap gap-2">
          <Button variant="ghost" onClick={guard(onStartOver)} className="gap-2">
            <RotateCcw className="size-4" aria-hidden />
            {t("sort.review.startOver")}
          </Button>
          <Button variant="outline" onClick={guard(onAnalyzeAgain)} className="gap-2">
            <Sparkles className="size-4" aria-hidden />
            {t("sort.review.analyzeAgain")}
          </Button>
        </div>
        <div className="flex items-center gap-3">
          {changedCount > 0 && (
            <span className="text-xs text-muted-foreground">{t("sort.review.changedCount", { count: changedCount, n: formatNumber(changedCount) })}</span>
          )}
          <Button size="lg" disabled={toMove === 0 || planning} onClick={() => void beginMove()} className="gap-2">
            {planning ? (
              <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />
            ) : (
              <MoveRight className="size-4 flip-rtl" aria-hidden />
            )}
            {t("sort.review.move", { count: toMove, n: formatNumber(toMove) })}
          </Button>
        </div>
      </div>

      <SkippedDialog open={skippedOpen} onOpenChange={setSkippedOpen} snap={snap} />

      {plan && (
        <ConflictDialog
          key={plan.summary.conflicts.map((c) => c.id).join(",")}
          open
          conflicts={plan.summary.conflicts.filter((c) => !c.resolution)}
          items={snap.items}
          busy={planning}
          onCancel={() => setPlan(null)}
          onConfirm={(r, rest) => void resolve(r, rest)}
        />
      )}

      <Dialog open={pending !== null} onOpenChange={(open) => !open && setPending(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>{t("sort.review.discardTitle")}</DialogTitle>
            <DialogDescription>{t("sort.review.discardBody", { count: changedCount, n: formatNumber(changedCount) })}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setPending(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                pending?.();
                setPending(null);
              }}
            >
              {t("sort.review.discard")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </motion.section>
  );
}

function Stat({ label, value, tone, onClick }: { label: string; value: string; tone?: "warning"; onClick?: () => void }) {
  const body = (
    <>
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className={cn("tabular mt-1 text-2xl font-semibold", tone === "warning" && "text-warning")}>{value}</dd>
    </>
  );
  const cls = "rounded-2xl border bg-card p-4 text-start shadow-soft";
  return onClick ? (
    <div className={cn(cls, "p-0")}>
      <button type="button" onClick={onClick} className="w-full rounded-2xl p-4 text-start transition-colors hover:bg-accent/60">
        {body}
      </button>
    </div>
  ) : (
    <div className={cls}>{body}</div>
  );
}

function FilterChip({ active, onClick, count, children }: { active: boolean; onClick: () => void; count: number; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={cn(
        "inline-flex items-center gap-2 rounded-full border px-3 py-1 text-sm transition-colors",
        active ? "border-brand bg-brand-tint text-foreground" : "bg-background/60 text-muted-foreground hover:bg-accent hover:text-foreground",
      )}
    >
      {children}
      <span className="tabular text-xs font-semibold">{formatNumber(count)}</span>
    </button>
  );
}

function FileList({ items, threshold }: { items: AnalyzedFile[]; threshold: number }) {
  const { t } = useTranslation();
  const parentRef = useRef<HTMLDivElement>(null);
  // eslint-disable-next-line react-hooks/incompatible-library -- rows re-render from props; no memoized consumers
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });

  if (items.length === 0) {
    return <p className="p-8 text-center text-sm text-muted-foreground">{t("sort.review.noMatches")}</p>;
  }
  return (
    <div
      ref={parentRef}
      className="max-h-[min(60vh,40rem)] min-h-40 overflow-auto overscroll-contain"
      role="list"
      aria-label={t("sort.review.listLabel")}
    >
      <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {virtualizer.getVirtualItems().map((v) => {
          const it = items[v.index]!;
          return (
            <div
              key={it.id}
              role="listitem"
              className="absolute inset-x-0 border-b last:border-b-0"
              style={{ height: ROW_HEIGHT, transform: `translateY(${v.start}px)` }}
            >
              <FileRow item={it} threshold={threshold} />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function FileRow({ item, threshold }: { item: AnalyzedFile; threshold: number }) {
  const { t } = useTranslation();
  const name = useCategoryName();
  const override = useAnalysis((s) => s.overrides[item.id]);
  const setOverride = useAnalysis((s) => s.setOverride);
  const { data: categories } = useQuery({ queryKey: ["categories"], queryFn: sortApi.categories, staleTime: Infinity });
  const value = override ?? item.category;
  const folder = item.relPath.includes("/") ? item.relPath.slice(0, item.relPath.lastIndexOf("/")) : null;

  return (
    <div className="grid h-full grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 px-4 sm:grid-cols-[minmax(0,1fr)_7.5rem_13rem]">
      <div className="flex min-w-0 items-center gap-3">
        <FileKindIcon kind={item.kind} />
        <div className="min-w-0">
          <p className="flex min-w-0 items-center gap-2 text-sm font-medium">
            <bdi className="filename truncate" title={item.relPath}>
              {item.name}
            </bdi>
            {override && (
              <Badge variant="outline" className="shrink-0 font-normal">
                {t("sort.review.changed")}
              </Badge>
            )}
          </p>
          <p className="flex min-w-0 items-center gap-1.5 truncate text-xs text-muted-foreground">
            {item.reviewReason && !override ? (
              <span className="inline-flex items-center gap-1 text-warning">
                <TriangleAlert className="size-3" aria-hidden />
                {t(`sort.review.reason.${item.reviewReason}`)}
                {item.reviewReason === "lowConfidence" && item.aiCategory && (
                  <span className="text-muted-foreground">· {t("sort.review.aiGuess", { category: name(item.aiCategory) })}</span>
                )}
              </span>
            ) : (
              <>
                <span>{formatBytes(item.size)}</span>
                {folder && (
                  <>
                    <span aria-hidden>·</span>
                    <bdi className="filename truncate">{folder}</bdi>
                  </>
                )}
              </>
            )}
          </p>
        </div>
      </div>

      <Confidence item={item} threshold={threshold} />

      <Select value={value} onValueChange={(c) => setOverride(item.id, c, item.category)}>
        <SelectTrigger size="sm" className="w-full min-w-0" aria-label={t("sort.review.categoryFor", { name: item.name })}>
          <SelectValue>
            <CategoryLabel id={value} />
          </SelectValue>
        </SelectTrigger>
        <SelectContent>
          {[...(categories ?? []).map((c) => c.id), NEEDS_REVIEW, KEEP_IN_PLACE].map((id) => (
            <SelectItem key={id} value={id}>
              <CategoryLabel id={id} />
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

function Confidence({ item, threshold }: { item: AnalyzedFile; threshold: number }) {
  const { t } = useTranslation();
  const method = item.cached ? t("sort.method.cached") : t(`sort.method.${item.method}`);
  if (item.confidence === null) {
    return <span className="hidden text-xs text-muted-foreground sm:block">{method}</span>;
  }
  const c = item.confidence;
  const tone = c < threshold ? "bg-warning" : c >= 0.8 ? "bg-success" : "bg-brand";
  return (
    <div className="hidden sm:block" title={t("sort.review.confidenceTitle", { value: formatPercent(c) })}>
      <div className="flex items-center justify-between gap-2 text-xs">
        <span className="tabular font-medium">{formatPercent(c)}</span>
        <span className="truncate text-muted-foreground">{method}</span>
      </div>
      <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-muted" aria-hidden>
        <div className={cn("h-full rounded-full", tone)} style={{ width: `${Math.round(c * 100)}%` }} />
      </div>
    </div>
  );
}

function SkippedDialog({ open, onOpenChange, snap }: { open: boolean; onOpenChange: (v: boolean) => void; snap: AnalysisSnapshot }) {
  const { t } = useTranslation();
  const entries = Object.entries(snap.skippedCounts) as [SkipReason, number][];
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("sort.skipped.title")}</DialogTitle>
          <DialogDescription>{t("sort.skipped.body")}</DialogDescription>
        </DialogHeader>
        <ul className="flex flex-wrap gap-2">
          {entries.map(([reason, n]) => (
            <li key={reason}>
              <Badge variant="secondary" className="gap-1.5 font-normal">
                {reason === "hidden" && <EyeOff aria-hidden />}
                {t(`sort.skipped.reason.${reason}`)}
                <span className="tabular font-semibold">{formatNumber(n)}</span>
              </Badge>
            </li>
          ))}
        </ul>
        {snap.skipped.length > 0 && (
          <ul className="max-h-72 divide-y overflow-auto overscroll-contain rounded-xl border text-sm">
            {snap.skipped.map((s) => (
              <li key={s.relPath + s.reason} className="flex items-center justify-between gap-3 px-3 py-2">
                <bdi className="filename truncate" title={s.relPath}>
                  {s.relPath}
                  {s.isDir && "/"}
                </bdi>
                <span className="shrink-0 text-xs text-muted-foreground">{t(`sort.skipped.reason.${s.reason}`)}</span>
              </li>
            ))}
          </ul>
        )}
      </DialogContent>
    </Dialog>
  );
}
