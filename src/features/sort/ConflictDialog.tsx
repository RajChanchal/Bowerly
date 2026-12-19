import { Fragment, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { ArrowLeft, ArrowRight, CopyCheck, FolderTree, ListOrdered, SkipForward, Files, FolderClosed, MoveRight } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { formatNumber } from "@/lib/format";
import type { AnalyzedFile, Conflict, Resolution } from "@/lib/api";
import { cn } from "@/lib/utils";
import { duplicatesFolderName, numberedName } from "./naming";

/** The overview list renders at most this many rows (it's collapsed by default). */
const LIST_CAP = 300;

interface Props {
  open: boolean;
  conflicts: Conflict[];
  items: AnalyzedFile[];
  busy: boolean;
  onCancel: () => void;
  /** Per-file choices, plus the "apply to all remaining" choice. */
  onConfirm: (resolutions: Record<number, Resolution>, rest: Resolution | null) => void;
}

/**
 * Walks through each conflict (a name already taken in the destination),
 * one at a time, before anything moves.
 */
export function ConflictDialog({ open, conflicts, items, busy, onCancel, onConfirm }: Props) {
  const { t } = useTranslation();
  const [index, setIndex] = useState(0);
  const [choices, setChoices] = useState<Record<number, Resolution>>({});
  const [applyAll, setApplyAll] = useState(false);
  const byId = useMemo(() => new Map(items.map((it) => [it.id, it])), [items]);

  const c = conflicts[Math.min(index, conflicts.length - 1)];
  if (!c) return null;
  const choice = choices[c.id] ?? "duplicatesFolder";
  const remaining = conflicts.length - index - 1;
  const last = index >= conflicts.length - 1;
  const finishing = last || applyAll;

  const next = () => {
    const all = { ...choices, [c.id]: choice };
    if (finishing) onConfirm(all, applyAll ? choice : null);
    else {
      setChoices(all);
      setIndex(index + 1);
    }
  };

  const other = c.with.type === "batch" ? byId.get(c.with.otherId) : undefined;
  const existingName = c.with.type === "disk" ? c.with.name : (other?.name ?? c.name);

  // Paths are segment lists so each name keeps its own direction (a Sindhi
  // folder next to a Latin file name would otherwise be reordered).
  const options: { value: Resolution; icon: typeof FolderTree; path: string[] | null }[] = [
    { value: "duplicatesFolder", icon: FolderTree, path: [c.destFolder, duplicatesFolderName(c.name), c.name] },
    { value: "rename", icon: ListOrdered, path: [c.destFolder, numberedName(c.name, 1)] },
    { value: "skip", icon: SkipForward, path: null },
  ];

  return (
    <Dialog open={open} onOpenChange={(o) => !o && !busy && onCancel()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("sort.conflicts.title", { count: conflicts.length, n: formatNumber(conflicts.length) })}</DialogTitle>
          <DialogDescription>{t("sort.conflicts.body")}</DialogDescription>
        </DialogHeader>

        {/* The current conflict */}
        <section aria-labelledby="conflict-name" className="rounded-xl border bg-muted/40 p-4">
          <p className="mb-2 text-xs font-medium text-muted-foreground" aria-live="polite">
            {t("sort.conflicts.position", { current: formatNumber(index + 1), total: formatNumber(conflicts.length) })}
          </p>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <bdi id="conflict-name" className="filename min-w-0 truncate font-semibold" title={c.name}>
              {c.name}
            </bdi>
            <MoveRight className="size-4 shrink-0 text-muted-foreground flip-rtl" aria-hidden />
            <span className="inline-flex min-w-0 items-center gap-1 text-sm text-muted-foreground">
              <FolderClosed className="size-4 shrink-0" aria-hidden />
              <bdi className="truncate">{c.destFolder}</bdi>
            </span>
            <IdenticalBadge conflict={c} />
          </div>
          <p className="mt-2 text-sm text-muted-foreground text-pretty">
            {c.with.type === "disk"
              ? c.with.isDir
                ? t("sort.conflicts.folderThere")
                : t("sort.conflicts.alreadyThere")
              : t("sort.conflicts.inBatch")}{" "}
            <bdi className="filename font-medium text-foreground">{existingName}</bdi>
            {other && other.relPath !== other.name && (
              <>
                {" "}
                <bdi className="filename text-xs">({other.relPath})</bdi>
              </>
            )}
          </p>
        </section>

        {/* Choice */}
        <RadioGroupPrimitive.Root
          value={choice}
          onValueChange={(v) => setChoices({ ...choices, [c.id]: v as Resolution })}
          aria-label={t("sort.conflicts.choiceLabel")}
          className="grid gap-2"
        >
          {options.map(({ value, icon: Icon, path }) => (
            <RadioGroupPrimitive.Item
              key={value}
              value={value}
              className={cn(
                "flex items-start gap-3 rounded-xl border p-3 text-start transition-colors",
                "hover:bg-accent/60 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50",
                "data-[state=checked]:border-brand data-[state=checked]:bg-brand-tint/60",
              )}
            >
              <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-lg bg-background text-brand shadow-soft">
                <Icon className="size-4" aria-hidden />
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-sm font-medium">{t(`sort.conflicts.option.${value}`)}</span>
                <span className="block text-xs text-muted-foreground">{t(`sort.conflicts.option.${value}Body`)}</span>
                {path ? (
                  <span dir="ltr" className="mt-1 block w-fit max-w-full truncate text-xs text-foreground/80" title={path.join("/")}>
                    {path.map((seg, i) => (
                      <Fragment key={i}>
                        {i > 0 && <span className="px-0.5 text-muted-foreground">/</span>}
                        <bdi className="filename">{seg}</bdi>
                      </Fragment>
                    ))}
                  </span>
                ) : (
                  <span className="mt-1 block text-xs text-foreground/80">{t("sort.conflicts.skipPreview")}</span>
                )}
              </span>
            </RadioGroupPrimitive.Item>
          ))}
        </RadioGroupPrimitive.Root>

        {remaining > 0 && (
          <div className="flex items-center gap-2">
            <Checkbox id="apply-all" checked={applyAll} onCheckedChange={(v) => setApplyAll(v === true)} />
            <Label htmlFor="apply-all" className="text-sm font-normal">
              {t("sort.conflicts.applyAll", { count: remaining, n: formatNumber(remaining) })}
            </Label>
          </div>
        )}

        {/* Every conflict, for orientation; click to jump back. */}
        {conflicts.length > 1 && (
          <details className="group rounded-xl border">
            <summary className="cursor-pointer select-none px-3 py-2 text-sm font-medium text-muted-foreground hover:text-foreground">
              {t("sort.conflicts.allTitle")}
            </summary>
            <ul className="max-h-44 divide-y overflow-auto overscroll-contain border-t text-sm">
              {conflicts.slice(0, Math.max(LIST_CAP, index + 1)).map((x, i) => {
                const chosen = i === index ? choice : choices[x.id];
                return (
                  <li key={x.id}>
                    <button
                      type="button"
                      disabled={i > index && !choices[x.id]}
                      onClick={() => setIndex(i)}
                      aria-current={i === index ? "step" : undefined}
                      className="flex w-full items-center gap-2 px-3 py-1.5 text-start hover:bg-accent/60 disabled:cursor-default disabled:hover:bg-transparent aria-[current=step]:bg-brand-tint/50"
                    >
                      <bdi className="filename min-w-0 flex-1 truncate">{x.name}</bdi>
                      {x.identical && <CopyCheck className="size-3.5 shrink-0 text-success" aria-label={t("sort.conflicts.identical")} />}
                      <span className="shrink-0 text-xs text-muted-foreground">
                        {chosen ? t(`sort.conflicts.option.${chosen}Short`) : "—"}
                      </span>
                    </button>
                  </li>
                );
              })}
              {conflicts.length > Math.max(LIST_CAP, index + 1) && (
                <li className="px-3 py-1.5 text-xs text-muted-foreground">+{formatNumber(conflicts.length - Math.max(LIST_CAP, index + 1))}</li>
              )}
            </ul>
          </details>
        )}

        <DialogFooter className="gap-2 sm:justify-between">
          <Button variant="ghost" onClick={onCancel} disabled={busy}>
            {t("common.cancel")}
          </Button>
          <div className="flex gap-2">
            {index > 0 && (
              <Button variant="outline" onClick={() => setIndex(index - 1)} disabled={busy} className="gap-2">
                <ArrowLeft className="size-4 flip-rtl" aria-hidden />
                {t("common.back")}
              </Button>
            )}
            <Button onClick={next} disabled={busy} className="gap-2">
              {finishing ? t("sort.conflicts.confirm") : t("sort.conflicts.next")}
              {finishing ? <Files className="size-4" aria-hidden /> : <ArrowRight className="size-4 flip-rtl" aria-hidden />}
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function IdenticalBadge({ conflict }: { conflict: Conflict }) {
  const { t } = useTranslation();
  if (conflict.with.type === "disk" && conflict.with.isDir) return null;
  if (conflict.identical === true)
    return (
      <Badge className="gap-1 border-success/30 bg-success/15 font-normal text-success">
        <CopyCheck aria-hidden />
        {t("sort.conflicts.identical")}
      </Badge>
    );
  if (conflict.identical === false)
    return (
      <Badge variant="outline" className="font-normal">
        {t("sort.conflicts.sameNameOnly")}
      </Badge>
    );
  return null;
}
