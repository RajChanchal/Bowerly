import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { toast } from "sonner";
import { FileWarning, FileX2, LoaderCircle, PenLine, Undo2 } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { formatNumber } from "@/lib/format";
import { errorCode, historyApi, type UndoChoice, type UndoIssue, type UndoTarget } from "@/lib/api";
import { cn } from "@/lib/utils";
import { restoreChoice } from "./undo";

interface Props {
  target: UndoTarget | null;
  /** e.g. the batch's folder or the file name, for the title. */
  label?: string;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
}

/**
 * Checks every file first; files that changed, vanished or whose original
 * place is taken are listed with a choice. Nothing is ever overwritten.
 */
export function UndoDialog({ target, label, onOpenChange, onDone }: Props) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const [choices, setChoices] = useState<Record<number, UndoChoice>>({});
  const [running, setRunning] = useState(false);
  const preview = useQuery({
    queryKey: ["undoPreview", target],
    queryFn: () => historyApi.undoPreview(target!),
    enabled: target !== null,
    gcTime: 0,
    staleTime: 0,
  });

  const close = (open: boolean) => {
    if (running) return;
    if (!open) setChoices({});
    onOpenChange(open);
  };

  const issues = preview.data?.issues ?? [];
  const restorable = issues.filter((i) => restoreChoice(i.kinds));
  const total = preview.data?.total ?? 0;
  const clean = total - issues.length;
  const chosenRestore = restorable.filter((i) => choices[i.moveId] && choices[i.moveId] !== "skip").length;
  const willRestore = clean + chosenRestore;
  const anyMissing = issues.some((i) => !restoreChoice(i.kinds));

  const setAll = (restore: boolean) =>
    setChoices(Object.fromEntries(restorable.map((i) => [i.moveId, restore ? restoreChoice(i.kinds)! : "skip"])));

  const apply = async () => {
    if (!target) return;
    setRunning(true);
    try {
      const r = await historyApi.undoApply(target, choices);
      const parts = [t("history.undo.doneRestored", { count: r.restored, n: formatNumber(r.restored) })];
      if (r.skipped) parts.push(t("history.undo.doneSkipped", { count: r.skipped, n: formatNumber(r.skipped) }));
      if (r.missing) parts.push(t("history.undo.doneMissing", { count: r.missing, n: formatNumber(r.missing) }));
      if (r.failed.length) {
        parts.push(t("history.undo.doneFailed", { count: r.failed.length, n: formatNumber(r.failed.length) }));
        toast.warning(parts.join(" · "));
      } else toast.success(parts.join(" · "));
      await qc.invalidateQueries({ queryKey: ["history"] });
      setChoices({});
      onOpenChange(false);
      onDone?.();
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    } finally {
      setRunning(false);
    }
  };

  return (
    <Dialog open={target !== null} onOpenChange={close}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>{target?.type === "file" ? t("history.undo.titleFile") : t("history.undo.titleBatch")}</DialogTitle>
          {label && (
            <p className="truncate text-sm text-muted-foreground" title={label}>
              <bdi className="filename">{label}</bdi>
            </p>
          )}
          <DialogDescription>{t("history.undo.body")}</DialogDescription>
        </DialogHeader>

        {preview.isPending ? (
          <p className="flex items-center gap-2 py-6 text-sm text-muted-foreground" role="status">
            <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />
            {t("history.undo.checking")}
          </p>
        ) : preview.isError ? (
          <p role="alert" className="py-4 text-sm text-destructive">
            {t(`errors.codes.${errorCode(preview.error)}`, { defaultValue: t("errors.generic") })}
          </p>
        ) : total === 0 ? (
          <p className="py-4 text-sm text-muted-foreground">{t("history.undo.nothing")}</p>
        ) : (
          <div className="space-y-3">
            <p className="text-sm">
              {issues.length === 0
                ? t("history.undo.allClear", { count: total, n: formatNumber(total) })
                : t("history.undo.someIssues", { count: issues.length, n: formatNumber(issues.length), total: formatNumber(total) })}
            </p>
            {issues.length > 0 && (
              <>
                {restorable.length > 1 && (
                  <div className="flex flex-wrap gap-2">
                    <Button size="sm" variant="outline" onClick={() => setAll(false)}>
                      {t("history.undo.skipAll")}
                    </Button>
                    <Button size="sm" variant="outline" onClick={() => setAll(true)}>
                      {t("history.undo.restoreAll")}
                    </Button>
                  </div>
                )}
                <ul className="max-h-72 divide-y overflow-auto overscroll-contain rounded-xl border">
                  {issues.map((i) => (
                    <IssueRow
                      key={i.moveId}
                      issue={i}
                      choice={choices[i.moveId] ?? "skip"}
                      onChoose={(c) => setChoices({ ...choices, [i.moveId]: c })}
                    />
                  ))}
                </ul>
              </>
            )}
          </div>
        )}

        <DialogFooter>
          <Button variant="outline" onClick={() => close(false)} disabled={running}>
            {t("common.cancel")}
          </Button>
          <Button onClick={() => void apply()} disabled={running || preview.isPending || (willRestore === 0 && !anyMissing)} className="gap-2">
            {running ? <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden /> : <Undo2 className="size-4" aria-hidden />}
            {t("history.undo.confirm", { count: willRestore, n: formatNumber(willRestore) })}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function IssueRow({ issue, choice, onChoose }: { issue: UndoIssue; choice: UndoChoice; onChoose: (c: UndoChoice) => void }) {
  const { t } = useTranslation();
  const restore = restoreChoice(issue.kinds);
  const Icon = issue.kinds.includes("missing") ? FileX2 : issue.kinds.includes("changed") ? PenLine : FileWarning;
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2.5">
      <Icon className={cn("size-4 shrink-0", issue.kinds.includes("missing") ? "text-destructive" : "text-warning")} aria-hidden />
      <div className="min-w-0 flex-1">
        <bdi className="filename block truncate text-sm font-medium" title={issue.movedTo}>
          {issue.fileName}
        </bdi>
        <p className="text-xs text-muted-foreground">{issue.kinds.map((k) => t(`history.undo.issue.${k}`)).join(" · ")}</p>
      </div>
      {restore ? (
        <RadioGroupPrimitive.Root
          value={choice}
          onValueChange={(v) => onChoose(v as UndoChoice)}
          orientation="horizontal"
          aria-label={t("history.undo.choiceFor", { name: issue.fileName })}
          className="inline-flex rounded-lg border bg-muted p-0.5"
        >
          {(["skip", restore] as UndoChoice[]).map((c) => (
            <RadioGroupPrimitive.Item
              key={c}
              value={c}
              className="rounded-md px-2.5 py-1 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 data-[state=checked]:bg-card data-[state=checked]:text-foreground data-[state=checked]:shadow-soft"
            >
              {t(`history.undo.choice.${c}`)}
            </RadioGroupPrimitive.Item>
          ))}
        </RadioGroupPrimitive.Root>
      ) : (
        <span className="text-xs text-muted-foreground">{t("history.undo.willMarkMissing")}</span>
      )}
    </li>
  );
}
