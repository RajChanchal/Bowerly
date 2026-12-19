import { useCallback, useDeferredValue, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { AnimatePresence, motion } from "motion/react";
import { toast } from "sonner";
import {
  Clock,
  Eraser,
  Folder,
  FolderOpen,
  FolderSync,
  GalleryHorizontalEnd,
  Grid3x3,
  LayoutGrid,
  List as ListIcon,
  Pin,
  RotateCw,
  Search,
  SearchX,
  Square,
  TriangleAlert,
  WandSparkles,
  type LucideIcon,
} from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api, errorCode, facesApi, isTauri, showcaseApi, type ListedFile, type TransferMode } from "@/lib/api";
import { formatDateTime, formatNumber, isolate } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useFolderDrop } from "@/features/sort/useFolderDrop";
import { useCategoryName } from "@/features/sort/categoryName";
import { KIND_FILTERS, SORT_KEYS, WHEN_FILTERS, selectRange, sinceFor, visibleFiles, type KindFilter, type SortKey, type WhenFilter } from "./filter";
import { SOURCES, TILE_MAX, TILE_MIN, useShowcase, type ShowcaseSource } from "./store";
import { Grid } from "./Grid";
import { List } from "./List";
import { PreviewDialog } from "./PreviewDialog";
import { PeopleStrip } from "./PeopleStrip";
import { SelectionBar, TransferPanel } from "./SelectionBar";
import { transferFinished, useTransfer } from "./transfer";
import { personNumbers } from "./faces";
import { FileActionsContext, isDraggingOut, useFileActionsValue } from "./actions";

const n = (x: number) => isolate(formatNumber(x));
const ALL = "__all__";

const SOURCE_ICONS: Record<ShowcaseSource, LucideIcon> = { folder: Folder, sorted: WandSparkles, pinned: Pin, recent: Clock };

async function pickFolder(title?: string): Promise<string | null> {
  if (!isTauri()) return "/Users/demo/Pictures/Wedding";
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

/** Folder | Sorted by Bowerly | Pinned | Recent, as tabs (arrow keys move between them). */
function SourceTabs() {
  const { t } = useTranslation();
  const source = useShowcase((s) => s.source);
  const setSource = useShowcase((s) => s.setSource);
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const onKey = (e: ReactKeyboardEvent, i: number) => {
    const rtl = document.documentElement.dir === "rtl";
    const step = e.key === "ArrowRight" ? (rtl ? -1 : 1) : e.key === "ArrowLeft" ? (rtl ? 1 : -1) : 0;
    const to = e.key === "Home" ? 0 : e.key === "End" ? SOURCES.length - 1 : step ? (i + step + SOURCES.length) % SOURCES.length : -1;
    if (to < 0) return;
    e.preventDefault();
    setSource(SOURCES[to]!);
    refs.current[to]?.focus();
  };
  return (
    <div role="tablist" aria-label={t("showcase.sources.label")} className="mb-4 flex w-fit max-w-full flex-wrap gap-1 rounded-xl border bg-card p-1 shadow-soft">
      {SOURCES.map((src, i) => {
        const Icon = SOURCE_ICONS[src];
        const on = src === source;
        return (
          <button
            key={src}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role="tab"
            id={`showcase-tab-${src}`}
            aria-selected={on}
            aria-controls="showcase-panel"
            tabIndex={on ? 0 : -1}
            onClick={() => setSource(src)}
            onKeyDown={(e) => onKey(e, i)}
            className={cn(
              "inline-flex h-9 touch-manipulation items-center gap-2 rounded-lg px-3 text-sm font-medium outline-none transition-colors focus-visible:ring-[3px] focus-visible:ring-ring/50",
              on ? "bg-brand text-primary-foreground shadow-sm" : "text-muted-foreground hover:bg-muted hover:text-foreground",
            )}
          >
            <Icon className="size-4" aria-hidden />
            {t(`showcase.sources.${src}`)}
          </button>
        );
      })}
    </div>
  );
}

/** Folders opened lately, one click to show again. */
function RecentFolders({ onPick }: { onPick: (path: string) => void }) {
  const { t } = useTranslation();
  const q = useQuery({ queryKey: ["showcase", "recentFolders"], queryFn: showcaseApi.recentFolders });
  if (!q.data?.length) return null;
  const base = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
  return (
    <section aria-labelledby="recent-folders" className="mt-6">
      <h2 id="recent-folders" className="mb-2 text-sm font-semibold text-muted-foreground">
        {t("showcase.recentFolders")}
      </h2>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-2">
        {q.data.map((p) => (
          <li key={p}>
            <button
              type="button"
              onClick={() => onPick(p)}
              title={p}
              className="flex w-full min-w-0 items-center gap-3 rounded-xl border bg-card p-3 text-start shadow-soft outline-none transition-colors hover:border-brand/50 focus-visible:ring-[3px] focus-visible:ring-ring/50"
            >
              <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-brand-tint text-brand">
                <FolderOpen className="size-4" aria-hidden />
              </span>
              <span className="min-w-0">
                <bdi className="filename block truncate text-sm font-medium">{base(p)}</bdi>
                <bdi className="filename block truncate text-xs text-muted-foreground">{p}</bdi>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function ShowcasePage() {
  const { t } = useTranslation();
  const s = useShowcase();
  const qc = useQueryClient();
  const categoryName = useCategoryName();
  const switchId = useId();
  const sizeId = useId();
  const collection = s.source !== "folder";

  const accept = useCallback(
    async (paths: string[]) => {
      const first = paths[0]!;
      if ((await api.pathKind(first)) !== "directory") {
        toast.error(t("sort.notAFolder"));
        return;
      }
      const st = useShowcase.getState();
      st.showFolder(first, st.includeSubfolders);
    },
    [t],
  );
  const hovering = useFolderDrop(accept, isDraggingOut);

  const listing = useQuery({
    queryKey: ["showcase", "list", s.folder, s.includeSubfolders],
    queryFn: () => showcaseApi.list(s.folder!, s.includeSubfolders),
    enabled: !collection && s.folder !== null,
    staleTime: 30_000,
    retry: false,
  });
  const coll = useQuery({
    queryKey: ["showcase", "collection", s.source],
    queryFn: () => showcaseApi.collection(s.source as Exclude<ShowcaseSource, "folder">),
    enabled: collection,
    retry: false,
  });
  const data = collection ? coll : listing;
  const all = useMemo(() => data.data?.files ?? [], [data.data]);
  const missingCount = useMemo(() => all.filter((f) => f.missing).length, [all]);

  const root = !collection ? (listing.data?.root ?? null) : null;
  const present = useMemo(() => new Set((listing.data?.files ?? []).map((f) => f.pathText)), [listing.data]);
  const people = useQuery({
    queryKey: ["faces", "people", root],
    queryFn: () => facesApi.people(root!),
    enabled: root !== null && s.person !== null,
  });
  const allowed = useMemo(() => {
    if (s.person === null || collection) return null;
    return new Set(people.data?.find((p) => p.id === s.person)?.paths ?? []);
  }, [people.data, s.person, collection]);

  // Sorted by Bowerly: the categories and sorts present, for the filters.
  const categories = useMemo(() => [...new Set(all.map((f) => f.category).filter((c): c is string => !!c))].sort(), [all]);
  const batches = useMemo(() => {
    const at = new Map<string, number>();
    for (const f of all) if (f.batchId) at.set(f.batchId, Math.max(at.get(f.batchId) ?? 0, f.at ?? 0));
    return [...at].sort((a, b) => b[1] - a[1]);
  }, [all]);

  const query = useDeferredValue(s.query);
  const sorted = s.source === "sorted";
  const files = useMemo(
    () =>
      visibleFiles(all, {
        query,
        kind: s.kind,
        sort: s.sort,
        allowed,
        category: sorted ? s.category : null,
        batch: sorted ? s.batch : null,
        since: sorted ? sinceFor(s.when) : null,
      }),
    [all, query, s.kind, s.sort, allowed, sorted, s.category, s.batch, s.when],
  );
  // Files that are gone can't be previewed or selected.
  const viewable = useMemo(() => files.filter((f) => !f.missing), [files]);
  const order = useMemo(() => viewable.map((f) => f.pathText), [viewable]);
  const [preview, setPreview] = useState<number | null>(null);
  const showPreview = useCallback((f: ListedFile) => setPreview(order.indexOf(f.pathText)), [order]);
  const actions = useFileActionsValue(s.source, showPreview);

  // After a move, the moved files are gone from here: reload and drop them from the selection.
  const transfer = useTransfer((x) => x.snap);
  const finishedJob = useRef<string | null>(null);
  useEffect(() => {
    if (!transfer || !transferFinished(transfer) || finishedJob.current === transfer.jobId) return;
    finishedJob.current = transfer.jobId;
    if (transfer.mode === "move") {
      void qc.invalidateQueries({ queryKey: ["showcase", "list"] });
      void qc.invalidateQueries({ queryKey: ["showcase", "collection"] });
      void qc.invalidateQueries({ queryKey: ["showcase", "pinned"] });
      useShowcase.getState().clearSelection();
    }
  }, [transfer, qc]);
  const busy = transfer !== null && !transferFinished(transfer);

  // Files that left the list (moved here or elsewhere) can't stay selected.
  useEffect(() => {
    const st = useShowcase.getState();
    if (!data.data || st.selected.size === 0) return;
    const ok = new Set(data.data.files.filter((f) => !f.missing).map((f) => f.pathText));
    const kept = [...st.selected].filter((p) => ok.has(p));
    if (kept.length !== st.selected.size) st.setSelected(new Set(kept));
  }, [data.data]);

  const activate = useCallback(
    (file: ListedFile, e: MouseEvent) => {
      const st = useShowcase.getState();
      if (e.shiftKey) st.setSelected(selectRange(order, st.selected, st.anchor, file.pathText));
      else if (e.metaKey || e.ctrlKey || st.selected.size > 0) st.toggle(file.pathText);
      else setPreview(order.indexOf(file.pathText));
    },
    [order],
  );
  const toggle = useCallback(
    (file: ListedFile, e: MouseEvent) => {
      const st = useShowcase.getState();
      if (e.shiftKey) st.setSelected(selectRange(order, st.selected, st.anchor, file.pathText));
      else st.toggle(file.pathText);
    },
    [order],
  );
  const selectAll = useCallback(() => {
    const st = useShowcase.getState();
    st.setSelected(new Set([...st.selected, ...order]));
  }, [order]);

  // ⌘/Ctrl+A selects everything shown; Esc clears the selection.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
      if (typing || preview !== null || document.querySelector("[role=dialog],[role=menu]")) return;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "a" && order.length) {
        e.preventDefault();
        selectAll();
      } else if (e.key === "Escape" && useShowcase.getState().selected.size) {
        useShowcase.getState().clearSelection();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [order, preview, selectAll]);

  const selectedPaths = () => [...new Set([...order.filter((p) => s.selected.has(p)), ...s.selected])];

  const startTransfer = async (mode: TransferMode) => {
    const paths = [...useShowcase.getState().selected];
    const dest = await pickFolder(t(mode === "move" ? "showcase.movePickerTitle" : "showcase.copyPickerTitle", { count: paths.length, n: n(paths.length) }));
    if (!dest) return;
    try {
      useTransfer.getState().adopt(await showcaseApi.transfer(paths, dest, mode));
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    }
  };

  // "Not {name}": while one person's photos are shown, take the selected ones away from them.
  const person = people.data?.find((p) => p.id === s.person) ?? null;
  const personName = person
    ? (person.name ?? t("showcase.people.unnamed", { n: n((personNumbers(people.data!).get(person.id) ?? 0) + 1) }))
    : "";
  const notPerson =
    person && !collection
      ? {
          name: personName,
          run: () => {
            const paths = [...useShowcase.getState().selected];
            facesApi.removeFromPerson(person.id, paths).then(
              () => {
                toast.success(t("showcase.people.removed", { name: personName, count: paths.length, n: n(paths.length) }));
                useShowcase.getState().clearSelection();
                if (paths.length >= person.paths.length) useShowcase.getState().setPerson(null);
                void qc.invalidateQueries({ queryKey: ["faces", "people"] });
              },
              (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") })),
            );
          },
        }
      : null;

  const browse = async () => {
    const picked = await pickFolder();
    if (picked) s.showFolder(picked, s.includeSubfolders);
  };

  const header = <PageHeader title={t("showcase.title")} subtitle={t("showcase.subtitle")} />;

  if (!collection && !s.folder)
    return (
      <FileActionsContext value={actions}>
        {header}
        <SourceTabs />
        <div id="showcase-panel" role="tabpanel" aria-labelledby="showcase-tab-folder">
          <motion.section
            aria-label={t("showcase.chooseTitle")}
            animate={{ scale: hovering ? 1.01 : 1 }}
            className={cn(
              "flex flex-col items-center rounded-2xl border-2 border-dashed bg-card/60 px-8 py-14 text-center shadow-soft transition-colors",
              hovering ? "border-brand bg-brand-tint/60" : "border-border",
            )}
          >
            <div className="mb-5 grid size-20 place-items-center rounded-3xl bg-brand-tint text-brand shadow-soft">
              <GalleryHorizontalEnd className="size-10" aria-hidden />
            </div>
            <h2 className="text-xl font-semibold text-balance">{hovering ? t("showcase.dropActive") : t("showcase.chooseTitle")}</h2>
            <p className="mt-1.5 max-w-md text-sm text-muted-foreground text-pretty">{t("showcase.chooseBody")}</p>
            <Button size="lg" className="mt-6" onClick={() => void browse()}>
              <FolderOpen aria-hidden />
              {t("showcase.browse")}
            </Button>
            <div className="mt-6 flex items-center gap-3">
              <Switch id={switchId} checked={s.includeSubfolders} onCheckedChange={s.setIncludeSubfolders} />
              <Label htmlFor={switchId}>{t("showcase.includeSubfolders")}</Label>
            </div>
          </motion.section>
          <RecentFolders onPick={(p) => s.showFolder(p, s.includeSubfolders)} />
          {transfer && (
            <div className="mt-6">
              <TransferPanel snap={transfer} />
            </div>
          )}
        </div>
      </FileActionsContext>
    );

  const total = all.length;
  const filtered = files.length !== total;
  const SourceIcon = SOURCE_ICONS[s.source];

  return (
    <FileActionsContext value={actions}>
      {header}
      <SourceTabs />

      <div id="showcase-panel" role="tabpanel" aria-labelledby={`showcase-tab-${s.source}`}>
        <div className="mb-4 flex flex-wrap items-center gap-3 rounded-2xl border bg-card p-3 shadow-soft">
          <div className="grid size-11 shrink-0 place-items-center rounded-xl bg-brand text-primary-foreground">
            <SourceIcon className="size-5" aria-hidden />
          </div>
          {collection ? (
            <div className="min-w-0 flex-1 basis-48">
              <p className="font-semibold">{t(`showcase.sources.${s.source}`)}</p>
              <p className="text-sm text-muted-foreground text-pretty">{t(`showcase.sourceHint.${s.source}`)}</p>
            </div>
          ) : (
            <>
              <div className="min-w-0 flex-1 basis-48">
                <p className="text-xs font-medium text-muted-foreground">{t("showcase.folder")}</p>
                <p className="truncate font-semibold" title={listing.data?.root ?? s.folder ?? ""}>
                  <bdi className="filename">{listing.data?.root ?? s.folder}</bdi>
                </p>
              </div>
              <div className="flex items-center gap-2">
                <Switch id={switchId} checked={s.includeSubfolders} onCheckedChange={s.setIncludeSubfolders} />
                <Label htmlFor={switchId} className="whitespace-nowrap">
                  {t("showcase.includeSubfolders")}
                </Label>
              </div>
            </>
          )}
          <Button variant="ghost" size="icon" onClick={() => void data.refetch()} aria-label={t("showcase.refresh")} disabled={data.isFetching}>
            <RotateCw className={cn(data.isFetching && "animate-spin motion-reduce:animate-none")} aria-hidden />
          </Button>
          {s.source === "recent" && total > 0 && (
            <Button variant="outline" onClick={() => actions.forgetRecent([])}>
              <Eraser aria-hidden />
              {t("showcase.clearRecent")}
            </Button>
          )}
          {!collection && (
            <Button variant="outline" onClick={() => void browse()}>
              <FolderSync aria-hidden />
              {t("showcase.change")}
            </Button>
          )}
        </div>

        {transfer && <TransferPanel snap={transfer} />}

        <div className="mb-5 flex flex-wrap items-center gap-3">
          <div className="relative min-w-48 flex-1">
            <Search className="pointer-events-none absolute start-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
            <input
              type="search"
              name="showcase-search"
              value={s.query}
              onChange={(e) => s.setQuery(e.target.value)}
              placeholder={t("showcase.search")}
              aria-label={t("showcase.search")}
              autoComplete="off"
              spellCheck={false}
              className="h-9 w-full rounded-lg border border-input bg-card ps-8 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
            />
          </div>
          <Select value={s.kind} onValueChange={(v) => s.setKind(v as KindFilter)}>
            <SelectTrigger className="w-44" aria-label={t("showcase.kind.label")}>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {KIND_FILTERS.map((k) => (
                <SelectItem key={k} value={k}>
                  {t(`showcase.kind.${k}`)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {sorted && categories.length > 0 && (
            <Select value={s.category ?? ALL} onValueChange={(v) => s.setCategory(v === ALL ? null : v)}>
              <SelectTrigger className="w-44" aria-label={t("showcase.filters.category")}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>{t("showcase.filters.allCategories")}</SelectItem>
                {categories.map((c) => (
                  <SelectItem key={c} value={c}>
                    {categoryName(c)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
          {sorted && batches.length > 1 && (
            <Select value={s.batch ?? ALL} onValueChange={(v) => s.setBatch(v === ALL ? null : v)}>
              <SelectTrigger className="w-52" aria-label={t("showcase.filters.batch")}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>{t("showcase.filters.allBatches")}</SelectItem>
                {batches.map(([id, at]) => (
                  <SelectItem key={id} value={id}>
                    {t("showcase.filters.batchAt", { when: formatDateTime(at) })}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
          {sorted && (
            <Select value={s.when} onValueChange={(v) => s.setWhen(v as WhenFilter)}>
              <SelectTrigger className="w-40" aria-label={t("showcase.filters.when")}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {WHEN_FILTERS.map((w) => (
                  <SelectItem key={w} value={w}>
                    {t(`showcase.filters.whenOptions.${w}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
          <Select value={s.sort} onValueChange={(v) => s.setSort(v as SortKey)}>
            <SelectTrigger className="w-40" aria-label={t("showcase.sort.label")}>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {SORT_KEYS.map((k) => (
                <SelectItem key={k} value={k}>
                  {t(`showcase.sort.${k}`)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <div role="radiogroup" aria-label={t("showcase.view.label")} className="flex rounded-lg border bg-card p-0.5">
            {(["grid", "list"] as const).map((v) => {
              const Icon = v === "grid" ? LayoutGrid : ListIcon;
              return (
                <button
                  key={v}
                  type="button"
                  role="radio"
                  aria-checked={s.view === v}
                  aria-label={t(`showcase.view.${v}`)}
                  title={t(`showcase.view.${v}`)}
                  onClick={() => s.setView(v)}
                  className={cn(
                    "grid size-8 touch-manipulation place-items-center rounded-md outline-none transition-colors focus-visible:ring-[3px] focus-visible:ring-ring/50",
                    s.view === v ? "bg-muted text-foreground" : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  <Icon className="size-4" aria-hidden />
                </button>
              );
            })}
          </div>
          {s.view === "grid" && (
            <div className="flex items-center gap-2">
              <Label htmlFor={sizeId} className="sr-only">
                {t("showcase.size")}
              </Label>
              <Grid3x3 className="size-4 text-muted-foreground" aria-hidden />
              <input
                id={sizeId}
                type="range"
                min={TILE_MIN}
                max={TILE_MAX}
                step={10}
                value={s.tile}
                onChange={(e) => s.setTile(Number(e.target.value))}
                className="w-28 accent-(--brand)"
              />
              <Square className="size-4 text-muted-foreground" aria-hidden />
            </div>
          )}
        </div>

        {root && present.size > 0 && <PeopleStrip folder={root} includeSubfolders={s.includeSubfolders} present={present} />}

        {data.isPending ? (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-3" aria-busy>
            {Array.from({ length: 12 }, (_, i) => (
              <Skeleton key={i} className="aspect-square rounded-xl" />
            ))}
          </div>
        ) : data.isError ? (
          <EmptyState
            icon={TriangleAlert}
            title={t(collection ? "showcase.collectionError" : "showcase.loadError")}
            body={t(`errors.codes.${errorCode(data.error)}`, { defaultValue: t("errors.generic") })}
            action={collection ? undefined : <Button onClick={() => void browse()}>{t("showcase.browse")}</Button>}
          />
        ) : total === 0 ? (
          <EmptyState
            icon={collection ? SourceIcon : GalleryHorizontalEnd}
            title={t(collection ? `showcase.empty.${s.source}.title` : "showcase.emptyTitle")}
            body={t(collection ? `showcase.empty.${s.source}.body` : "showcase.emptyBody")}
            action={
              s.source === "sorted" ? (
                <Button asChild>
                  <Link to="/">{t("showcase.empty.sorted.action")}</Link>
                </Button>
              ) : undefined
            }
          />
        ) : (
          <>
            <p className="mb-3 text-sm text-muted-foreground tabular-nums" aria-live="polite">
              {filtered
                ? t("showcase.countFiltered", { shown: n(files.length), total: n(total) })
                : t("showcase.count", { count: total, n: n(total) })}
              {missingCount > 0 && <> · {t("showcase.missingCount", { count: missingCount, n: n(missingCount) })}</>}
            </p>
            {data.data?.truncated && (
              <p role="note" className="mb-3 rounded-xl border border-warning/40 bg-warning/10 px-3 py-2 text-sm">
                {t("showcase.truncated", { n: n(total) })}
              </p>
            )}
            {files.length === 0 ? (
              <EmptyState icon={SearchX} title={t("showcase.noMatches")} body={t("showcase.noMatchesBody")} />
            ) : s.view === "grid" ? (
              <Grid files={files} tile={s.tile} selected={s.selected} onActivate={activate} onToggle={toggle} />
            ) : (
              <List files={files} selected={s.selected} onActivate={activate} onToggle={toggle} />
            )}
          </>
        )}
      </div>

      <AnimatePresence>
        {s.selected.size > 0 && (
          <SelectionBar
            count={s.selected.size}
            visible={viewable.length}
            paths={selectedPaths}
            onSelectAll={selectAll}
            onClear={s.clearSelection}
            onTransfer={(m) => void startTransfer(m)}
            busy={busy}
            notPerson={notPerson}
          />
        )}
      </AnimatePresence>

      <PreviewDialog
        files={viewable}
        index={preview}
        onIndex={setPreview}
        onClose={() => setPreview(null)}
        selected={s.selected}
        onToggle={(f) => useShowcase.getState().toggle(f.pathText)}
      />
    </FileActionsContext>
  );
}
