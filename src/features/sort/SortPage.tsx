import { useCallback, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "motion/react";
import { toast } from "sonner";
import { FolderOpen, FolderInput, ScanSearch, ListChecks, MoveRight, Sparkles, TriangleAlert, LoaderCircle, Shapes, FolderSync } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { Label } from "@/components/ui/label";
import { api, errorCode, isTauri, sortApi } from "@/lib/api";
import i18n, { LANGUAGES } from "@/i18n";
import { useSettings } from "@/stores/settings";
import { cn } from "@/lib/utils";
import { useSortStore } from "./store";
import { useFolderDrop } from "./useFolderDrop";
import { isActive, useAnalysis } from "./analysis";
import { AnalysisLive } from "./AnalysisLive";
import { ReviewView } from "./ReviewView";
import { useCategoriesState } from "./categoryName";
import { MovingView, ResultsView } from "./MoveViews";
import { useMoves } from "./moves";

/**
 * Category folder names in every language, so a re-sort with "include
 * subfolders" doesn't dig into folders an earlier sort created.
 */
function sortedFolderNames(custom: Record<string, string> = {}): string[] {
  const names = new Set<string>(Object.values(custom));
  for (const l of LANGUAGES) {
    const bundle = i18n.getResourceBundle(l.code, "translation") as { categories?: { names?: Record<string, unknown> } } | undefined;
    for (const n of Object.values(bundle?.categories?.names ?? {})) if (typeof n === "string") names.add(n);
  }
  return [...names];
}

export function SortPage() {
  const { t } = useTranslation();
  const switchId = useId();
  const { folder, setFolder, includeSubfolders, setIncludeSubfolders } = useSortStore();
  const defaultSubfolders = useSettings((s) => s.settings.includeSubfolders);
  const hasModel = useSettings((s) => s.settings.activeModelId !== null);
  const subfolders = includeSubfolders ?? defaultSubfolders;
  // Folders named by the user, also skipped when sorting a folder again.
  const customNames = useCategoriesState().data?.names;

  const accept = useCallback(
    async (paths: string[]) => {
      if (paths.length > 1) toast.info(t("sort.multipleDropped"));
      const first = paths[0]!;
      const kind = await api.pathKind(first);
      if (kind !== "directory") {
        toast.error(t("sort.notAFolder"));
        return;
      }
      setFolder(first);
    },
    [setFolder, t],
  );

  const hovering = useFolderDrop(accept);
  const snap = useAnalysis((s) => s.snap);
  const move = useMoves((s) => s.snap);
  const [starting, setStarting] = useState<null | "ai" | "type">(null);

  const start = async (useAi: boolean, target = folder, sub = subfolders) => {
    if (!target) return;
    setStarting(useAi ? "ai" : "type");
    try {
      await sortApi.clear();
      useAnalysis.getState().reset();
      useMoves.getState().set(null);
      useAnalysis.getState().setSnapshot(await sortApi.start(target, sub, sortedFolderNames(customNames), useAi));
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    } finally {
      setStarting(null);
    }
  };

  const startOver = async () => {
    await sortApi.clear();
    useAnalysis.getState().reset();
    useMoves.getState().set(null);
  };

  if (snap) {
    const header = <PageHeader title={t("sort.title")} subtitle={t("sort.subtitle")} />;
    if (move && move.analysisJobId === snap.jobId)
      return (
        <>
          {header}
          {move.state === "running" ? <MovingView snap={move} /> : <ResultsView snap={move} onStartOver={() => void startOver()} />}
        </>
      );
    if (isActive(snap.state))
      return (
        <>
          {header}
          <AnalysisLive snap={snap} />
        </>
      );
    if (snap.state === "failed")
      return (
        <>
          {header}
          <div role="alert" className="mx-auto flex max-w-md flex-col items-center rounded-2xl border bg-card px-8 py-12 text-center shadow-soft">
            <span className="mb-4 grid size-14 place-items-center rounded-2xl bg-destructive/10 text-destructive">
              <TriangleAlert className="size-7" aria-hidden />
            </span>
            <h2 className="text-lg font-semibold">{t("sort.analysis.failedTitle")}</h2>
            <p className="mt-2 text-sm text-muted-foreground text-pretty">
              {t(`errors.codes.${snap.error?.code ?? "generic"}`, { defaultValue: t("errors.generic") })}
            </p>
            <div className="mt-6 flex gap-2">
              <Button onClick={() => void start(snap.useAi, snap.folder, snap.includeSubfolders)}>{t("sort.analysis.retry")}</Button>
              <Button variant="outline" onClick={() => void startOver()}>
                {t("sort.review.startOver")}
              </Button>
            </div>
          </div>
        </>
      );
    return (
      <>
        {header}
        <ReviewView
          snap={snap}
          onStartOver={() => void startOver()}
          onAnalyzeAgain={() => void start(snap.useAi, snap.folder, snap.includeSubfolders)}
        />
      </>
    );
  }

  const browse = async () => {
    if (!isTauri()) return;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") setFolder(picked);
  };

  return (
    <>
      <PageHeader title={t("sort.title")} subtitle={t("sort.subtitle")} />

      <motion.section
        aria-label={t("sort.dropTitle")}
        animate={{ scale: hovering ? 1.01 : 1 }}
        transition={{ type: "spring", stiffness: 300, damping: 25 }}
        className={cn(
          "relative overflow-hidden rounded-2xl border-2 border-dashed bg-card/60 p-10 text-center shadow-soft transition-colors sm:p-14",
          hovering ? "border-brand bg-brand-tint/60" : "border-border",
        )}
      >
        <div
          aria-hidden
          className="pointer-events-none absolute inset-x-0 -top-24 mx-auto h-48 w-2/3 rounded-full bg-brand/10 blur-3xl"
        />
        <AnimatePresence mode="wait" initial={false}>
          {folder ? (
            <motion.div
              key="selected"
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              className="relative flex flex-col items-center"
            >
              <div className="flex w-full max-w-xl items-center gap-3 rounded-2xl border bg-background/80 p-3 text-start shadow-soft">
                <div className="grid size-12 shrink-0 place-items-center rounded-xl bg-brand text-primary-foreground">
                  <FolderOpen className="size-6" aria-hidden />
                </div>
                <div className="min-w-0 flex-1">
                  <p className="text-xs font-medium text-muted-foreground">{t("sort.selected")}</p>
                  <p className="truncate font-semibold" title={folder}>
                    <bdi className="filename">{folder}</bdi>
                  </p>
                </div>
                <Button variant="outline" onClick={browse} disabled={starting !== null} className="shrink-0">
                  <FolderSync aria-hidden />
                  {t("sort.change")}
                </Button>
              </div>
              <div className="mt-4 grid w-full max-w-xl gap-3 sm:grid-cols-2">
                <ModeButton
                  primary
                  icon={Sparkles}
                  title={t("sort.mode.ai")}
                  body={hasModel ? t("sort.mode.aiBody") : t("sort.mode.aiNoModel")}
                  busy={starting === "ai"}
                  disabled={starting !== null || !hasModel}
                  onClick={() => void start(true)}
                />
                <ModeButton
                  icon={Shapes}
                  title={t("sort.mode.type")}
                  body={t("sort.mode.typeBody")}
                  busy={starting === "type"}
                  disabled={starting !== null}
                  onClick={() => void start(false)}
                />
              </div>
              <p className="mt-3 text-xs text-muted-foreground">{t("sort.previewHint")}</p>
            </motion.div>
          ) : (
            <motion.div
              key="empty"
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              className="relative flex flex-col items-center"
            >
              <motion.div
                animate={{ y: hovering ? -4 : 0 }}
                className="mb-5 grid size-20 place-items-center rounded-3xl bg-brand-tint text-brand shadow-soft"
              >
                <FolderInput className="size-10" aria-hidden />
              </motion.div>
              <h2 className="text-xl font-semibold">{hovering ? t("sort.dropActive") : t("sort.dropTitle")}</h2>
              <p className="mt-1.5 text-sm text-muted-foreground">{t("sort.dropHint")}</p>
              <div className="mt-6 flex items-center gap-3 text-sm text-muted-foreground">
                <span className="h-px w-10 bg-border" />
                {t("common.or")}
                <span className="h-px w-10 bg-border" />
              </div>
              <Button size="lg" className="mt-5" onClick={browse}>
                {t("sort.browse")}
              </Button>
            </motion.div>
          )}
        </AnimatePresence>

        <div className="relative mt-8 flex items-center justify-center gap-3">
          <Switch id={switchId} checked={subfolders} onCheckedChange={setIncludeSubfolders} />
          <Label htmlFor={switchId}>{t("sort.includeSubfolders")}</Label>
        </div>
      </motion.section>

      <ol className="mt-8 grid gap-4 sm:grid-cols-3">
        {(
          [
            ["analyze", ScanSearch],
            ["review", ListChecks],
            ["move", MoveRight],
          ] as const
        ).map(([key, Icon], i) => (
          <motion.li
            key={key}
            initial={{ opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 0.05 * i + 0.1 }}
            className="rounded-2xl border bg-card p-5 shadow-soft"
          >
            <div className="flex items-center gap-3">
              <span className="grid size-9 place-items-center rounded-xl bg-brand-tint text-brand">
                <Icon className={cn("size-[1.1rem]", key === "move" && "flip-rtl")} aria-hidden />
              </span>
              <h3 className="font-semibold">{t(`sort.steps.${key}`)}</h3>
            </div>
            <p className="mt-2.5 text-sm text-muted-foreground text-pretty">{t(`sort.steps.${key}Body`)}</p>
          </motion.li>
        ))}
      </ol>
    </>
  );
}

function ModeButton({
  icon: Icon,
  title,
  body,
  primary,
  busy,
  disabled,
  onClick,
}: {
  icon: LucideIcon;
  title: string;
  body: string;
  primary?: boolean;
  busy: boolean;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      aria-busy={busy}
      className={cn(
        "group flex items-start gap-3 rounded-2xl border p-4 text-start shadow-soft transition-[background-color,box-shadow,transform]",
        "focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-60",
        "enabled:hover:-translate-y-0.5 enabled:hover:shadow-lift motion-reduce:enabled:hover:translate-y-0",
        primary ? "border-brand bg-brand text-primary-foreground" : "bg-card hover:bg-accent/60",
      )}
    >
      <span
        className={cn(
          "grid size-9 shrink-0 place-items-center rounded-xl",
          primary ? "bg-primary-foreground/15" : "bg-brand-tint text-brand",
        )}
      >
        {busy ? <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden /> : <Icon className="size-4" aria-hidden />}
      </span>
      <span className="min-w-0">
        <span className="block font-semibold">{title}</span>
        <span className={cn("mt-0.5 block text-xs text-pretty", primary ? "text-primary-foreground/85" : "text-muted-foreground")}>{body}</span>
      </span>
    </button>
  );
}
