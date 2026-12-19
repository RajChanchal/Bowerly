import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { motion } from "motion/react";
import { CheckCheck, ChevronDown, Copy, CopyPlus, Files, FolderOpen, FolderInput, LoaderCircle, UserX, X } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Progress } from "@/components/ui/progress";
import { errorCode, showcaseApi, type TransferMode, type TransferSnapshot } from "@/lib/api";
import { formatNumber, isolate } from "@/lib/format";
import { useFileActions } from "./actions";
import { transferFinished, useTransfer } from "./transfer";

const n = (x: number) => isolate(formatNumber(x));

/** Sticky bar for the selected files: copy paths or files, copy to…, move to…. */
export function SelectionBar({
  count,
  visible,
  paths,
  onSelectAll,
  onClear,
  onTransfer,
  busy,
  notPerson,
}: {
  count: number;
  visible: number;
  paths: () => string[];
  onSelectAll: () => void;
  onClear: () => void;
  onTransfer: (mode: TransferMode) => void;
  busy: boolean;
  /** While showing one person's photos: "Not {name}" for the selected ones. */
  notPerson?: { name: string; run: () => void } | null;
}) {
  const { t } = useTranslation();
  const actions = useFileActions();
  return (
    <motion.div
      role="region"
      aria-label={t("showcase.selectionLabel")}
      initial={{ opacity: 0, y: 12 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 12 }}
      className="sticky bottom-4 z-20 mx-auto mt-6 flex w-fit max-w-full flex-wrap items-center gap-2 rounded-2xl border bg-card/95 p-2 shadow-lift backdrop-blur"
    >
      <Button variant="ghost" size="icon" onClick={onClear} aria-label={t("showcase.clear")}>
        <X aria-hidden />
      </Button>
      <p className="px-1 text-sm font-semibold tabular-nums" aria-live="polite">
        {t("showcase.selectedCount", { count, n: n(count) })}
      </p>
      {count < visible && (
        <Button variant="ghost" onClick={onSelectAll}>
          <CheckCheck aria-hidden />
          {t("showcase.selectAll", { n: n(visible) })}
        </Button>
      )}
      <span aria-hidden className="mx-1 h-6 w-px bg-border" />
      {notPerson && (
        <Button variant="outline" onClick={notPerson.run}>
          <UserX aria-hidden />
          {t("showcase.people.notPerson", { name: notPerson.name })}
        </Button>
      )}
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger asChild>
          <Button variant="outline">
            <Copy aria-hidden />
            {t("showcase.copy")}
            <ChevronDown className="opacity-60" aria-hidden />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="center" side="top">
          <DropdownMenuItem onSelect={() => actions.copyFiles(paths())}>
            <Files aria-hidden />
            {t("showcase.actions.copyFiles", { count })}
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => actions.copyPaths(paths())}>
            <Copy aria-hidden />
            {t("showcase.copyPaths")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button variant="outline" onClick={() => onTransfer("copy")} disabled={busy}>
        <CopyPlus aria-hidden />
        {t("showcase.copyTo")}
      </Button>
      <Button onClick={() => onTransfer("move")} disabled={busy}>
        <FolderInput aria-hidden />
        {t("showcase.moveTo")}
      </Button>
    </motion.div>
  );
}

/** Progress, then the outcome, of the last copy or move. */
export function TransferPanel({ snap }: { snap: TransferSnapshot }) {
  const { t } = useTranslation();
  const p = snap.progress;
  const done = transferFinished(snap);
  // Events drive the panel; a slow poll is the safety net if one is missed.
  useEffect(() => {
    if (done) return;
    const id = window.setInterval(() => {
      void showcaseApi.get().then((s) => s && useTransfer.getState().adopt(s));
    }, 1000);
    return () => window.clearInterval(id);
  }, [done, snap.jobId]);
  const verb = snap.mode === "move" ? "moving" : "copying";
  const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
  const folder = snap.destination.split(/[\\/]/).filter(Boolean).pop() ?? snap.destination;

  return (
    <section
      aria-label={t("showcase.transfer.label")}
      className="mb-6 rounded-2xl border bg-card p-4 shadow-soft"
    >
      {!done ? (
        <div className="flex items-center gap-3">
          <LoaderCircle className="size-5 shrink-0 animate-spin text-brand motion-reduce:animate-none" aria-hidden />
          <div className="min-w-0 flex-1">
            <p className="text-sm font-medium" aria-live="polite">
              {t(snap.phase === "checking" ? "showcase.transfer.checking" : `showcase.transfer.${verb}`, {
                done: n(p.done),
                total: n(p.total),
              })}
            </p>
            <Progress value={p.total ? (p.done / p.total) * 100 : 0} className="mt-2" aria-label={t("showcase.transfer.label")} />
            {p.current && (
              <p className="mt-1.5 truncate text-xs text-muted-foreground">
                <bdi className="filename">{p.current}</bdi>
              </p>
            )}
          </div>
          <Button variant="outline" onClick={() => void showcaseApi.cancel(snap.jobId)}>
            {t("showcase.transfer.stop")}
          </Button>
        </div>
      ) : (
        <div className="flex flex-wrap items-center gap-3">
          <div className="min-w-0 flex-1" role="status">
            {snap.state === "failed" ? (
              <p className="text-sm font-medium text-destructive">{t("showcase.transfer.error")}</p>
            ) : (
              <p className="text-sm font-medium">
                {t(snap.mode === "move" ? "showcase.transfer.moved" : "showcase.transfer.copied", { count: p.moved, n: n(p.moved) })}{" "}
                <span className="text-muted-foreground">
                  {t("showcase.transfer.to")} <bdi className="filename font-medium text-foreground">{folder}</bdi>
                </span>
              </p>
            )}
            <p className="mt-0.5 text-xs text-muted-foreground">
              {[
                snap.state === "cancelled" && t("showcase.transfer.stopped"),
                p.failed > 0 && t("showcase.transfer.failed", { count: p.failed, n: n(p.failed) }),
                snap.alreadyThere > 0 && t("showcase.transfer.alreadyThere", { count: snap.alreadyThere, n: n(snap.alreadyThere) }),
                snap.inHistory && t("showcase.transfer.undoHint"),
              ]
                .filter(Boolean)
                .join(" ")}
            </p>
          </div>
          {snap.state !== "failed" && p.moved > 0 && (
            <Button variant="outline" onClick={() => showcaseApi.openDestination().catch(fail)}>
              <FolderOpen aria-hidden />
              {t("showcase.transfer.openFolder")}
            </Button>
          )}
          <Button variant="ghost" onClick={() => useTransfer.getState().dismiss()}>
            {t("showcase.transfer.dismiss")}
          </Button>
        </div>
      )}
    </section>
  );
}
