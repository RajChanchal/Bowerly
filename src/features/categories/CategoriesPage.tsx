import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { motion } from "motion/react";
import { toast } from "sonner";
import {
  ArrowDown,
  ArrowUp,
  CircleQuestionMark,
  Copy,
  Ellipsis,
  FileStack,
  Image,
  Pencil,
  Plus,
  RotateCcw,
  Shapes,
  Sparkles,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Skeleton } from "@/components/ui/skeleton";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import {
  categoriesApi,
  errorCode,
  NEEDS_REVIEW,
  type CategoriesState,
  type CategoryInput,
  type CategoryPreset,
  type CategoryRow,
  type Method,
} from "@/lib/api";
import { formatNumber } from "@/lib/format";
import { CategoryLabel } from "@/features/sort/CategoryLabel";
import { CATEGORIES_STATE_KEY, useCategoriesState } from "@/features/sort/categoryName";
import { CategoryEditor, ConfirmDialog, NameDialog } from "./CategoryDialogs";
import { useDisplayName } from "./names";

const GROUPS: { method: Method; icon: LucideIcon }[] = [
  { method: "vision", icon: Image },
  { method: "text", icon: FileStack },
  { method: "rule", icon: Shapes },
];

type Pending =
  | { kind: "delete"; row: CategoryRow }
  | { kind: "newSet" }
  | { kind: "renameSet"; preset: CategoryPreset }
  | { kind: "deleteSet"; preset: CategoryPreset }
  | { kind: "restore" }
  | null;

export function CategoriesPage() {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const display = useDisplayName();
  const { data: state, isPending } = useCategoriesState();
  const [editing, setEditing] = useState<{ row: CategoryRow } | { method: Method } | null>(null);
  const [pending, setPending] = useState<Pending>(null);

  const presetName = (p: CategoryPreset) => p.name || t("categories.preset.default");

  /** Runs an edit; the result replaces the cached state. Resolves whether it worked. */
  const run = async (call: Promise<CategoriesState>, done?: string): Promise<boolean> => {
    try {
      qc.setQueryData(CATEGORIES_STATE_KEY, await call);
      // The Sort screen reads the active set separately.
      void qc.invalidateQueries({ queryKey: ["categories"] });
      if (done) toast.success(done);
      return true;
    } catch (e) {
      toast.error(
        t(`errors.codes.${errorCode(e)}`, {
          defaultValue: t("errors.generic"),
        }),
      );
      return false;
    }
  };

  const save = (input: CategoryInput) => {
    const name = input.folderName ?? (input.id ? t(`categories.names.${input.id}`) : "");
    return run(categoriesApi.save(input), input.id ? t("categories.saved") : t("categories.added", { name }));
  };

  const move = (rows: CategoryRow[], index: number, by: -1 | 1) => {
    const ids = rows.map((r) => r.id);
    [ids[index], ids[index + by]] = [ids[index + by]!, ids[index]!];
    void run(categoriesApi.reorder(rows[index]!.method, ids));
  };

  const active = state?.presets.find((p) => p.active);

  return (
    <>
      <PageHeader title={t("categories.title")} subtitle={t("categories.subtitle")} />

      {isPending || !state || !active ? (
        <div className="space-y-4" aria-hidden>
          <Skeleton className="h-24 rounded-2xl" />
          <Skeleton className="h-64 rounded-2xl" />
        </div>
      ) : (
        <motion.div initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.25, ease: "easeOut" }} className="space-y-6">
          {/* The active set, and what can be done with sets. */}
          <section aria-labelledby="set-label" className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-2xl border bg-card p-5 shadow-soft">
            <div className="min-w-0 flex-1 basis-60">
              <h2 id="set-label" className="font-semibold">
                {t("categories.preset.label")}
              </h2>
              <p className="mt-0.5 text-sm text-muted-foreground text-pretty">{t("categories.preset.hint")}</p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Select
                value={String(active.id)}
                onValueChange={(v) => {
                  const p = state.presets.find((x) => String(x.id) === v);
                  if (p) void run(categoriesApi.activatePreset(p.id), t("categories.preset.switched", { name: presetName(p) }));
                }}
              >
                <SelectTrigger aria-labelledby="set-label" className="w-56">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {state.presets.map((p) => (
                    <SelectItem key={p.id} value={String(p.id)}>
                      <span dir="auto" className="truncate">
                        {presetName(p)}
                      </span>
                      <span className="ms-2 text-xs text-muted-foreground tabular">
                        {t("categories.preset.count", {
                          count: p.count,
                          n: formatNumber(p.count),
                        })}
                      </span>
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Button variant="outline" className="gap-2" onClick={() => setPending({ kind: "newSet" })}>
                <Copy className="size-4" aria-hidden />
                {t("categories.preset.saveAs")}
              </Button>
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="ghost" size="icon" aria-label={t("categories.preset.more")}>
                    <Ellipsis className="size-4" aria-hidden />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem onSelect={() => setPending({ kind: "renameSet", preset: active })}>
                    <Pencil className="size-4" aria-hidden />
                    {t("categories.preset.rename")}
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => setPending({ kind: "restore" })}>
                    <RotateCcw className="size-4" aria-hidden />
                    {t("categories.preset.restore")}
                  </DropdownMenuItem>
                  {!active.builtin && (
                    <>
                      <DropdownMenuSeparator />
                      <DropdownMenuItem variant="destructive" onSelect={() => setPending({ kind: "deleteSet", preset: active })}>
                        <Trash2 className="size-4" aria-hidden />
                        {t("categories.preset.delete")}
                      </DropdownMenuItem>
                    </>
                  )}
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          </section>

          <p className="text-sm text-muted-foreground">{t("categories.intro")}</p>

          {GROUPS.map(({ method, icon: Icon }) => {
            const rows = state.categories.filter((c) => c.method === method);
            const headingId = `group-${method}`;
            return (
              <section key={method} aria-labelledby={headingId} className="rounded-2xl border bg-card shadow-soft">
                <header className="flex flex-wrap items-start gap-3 border-b p-5">
                  <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-brand/10 text-brand">
                    <Icon className="size-5" aria-hidden />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <h2 id={headingId} className="font-semibold">
                        {t(`categories.groups.${method}.title`)}
                      </h2>
                      <Badge variant={method === "rule" ? "outline" : "secondary"} className="gap-1">
                        {method !== "rule" && <Sparkles className="size-3" aria-hidden />}
                        {t(`categories.groups.${method}.badge`)}
                      </Badge>
                    </div>
                    <p className="mt-1 max-w-prose text-sm text-muted-foreground text-pretty">{t(`categories.groups.${method}.hint`)}</p>
                  </div>
                </header>
                <ul className="divide-y">
                  {rows.map((row, i) => (
                    <CategoryItem
                      key={row.id}
                      row={row}
                      first={i === 0}
                      last={i === rows.length - 1}
                      onUp={() => move(rows, i, -1)}
                      onDown={() => move(rows, i, 1)}
                      onEdit={() => setEditing({ row })}
                      onDelete={() => setPending({ kind: "delete", row })}
                    />
                  ))}
                </ul>
                <div className="border-t p-3">
                  <Button variant="ghost" className="gap-2 text-brand hover:text-brand" onClick={() => setEditing({ method })}>
                    <Plus className="size-4" aria-hidden />
                    {t(`categories.groups.${method}.add`)}
                  </Button>
                </div>
              </section>
            );
          })}

          <p className="flex items-start gap-2 text-sm text-muted-foreground">
            <CircleQuestionMark className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
            {t("categories.needsReview", {
              name: t(`categories.names.${NEEDS_REVIEW}`),
            })}
          </p>
        </motion.div>
      )}

      <CategoryEditor target={editing} rows={state?.categories ?? []} onClose={() => setEditing(null)} onSave={save} />

      <ConfirmDialog
        open={pending?.kind === "delete"}
        title={pending?.kind === "delete" ? t("categories.deleteTitle", { name: display(pending.row) }) : ""}
        body={t("categories.deleteBody")}
        confirm={t("categories.deleteConfirm")}
        onClose={() => setPending(null)}
        onConfirm={() =>
          pending?.kind === "delete" ? run(categoriesApi.remove(pending.row.id), t("categories.deleted", { name: display(pending.row) })) : Promise.resolve()
        }
      />
      <ConfirmDialog
        open={pending?.kind === "restore"}
        title={t("categories.preset.restoreTitle")}
        body={t("categories.preset.restoreBody")}
        confirm={t("categories.preset.restoreConfirm")}
        destructive={false}
        onClose={() => setPending(null)}
        onConfirm={() => run(categoriesApi.restoreDefaults(), t("categories.preset.restored"))}
      />
      <ConfirmDialog
        open={pending?.kind === "deleteSet"}
        title={
          pending?.kind === "deleteSet"
            ? t("categories.preset.deleteTitle", {
                name: presetName(pending.preset),
              })
            : ""
        }
        body={t("categories.preset.deleteBody")}
        confirm={t("categories.preset.deleteConfirm")}
        onClose={() => setPending(null)}
        onConfirm={() =>
          pending?.kind === "deleteSet" ? run(categoriesApi.removePreset(pending.preset.id), t("categories.preset.deleted")) : Promise.resolve()
        }
      />
      <NameDialog
        open={pending?.kind === "newSet"}
        title={t("categories.preset.newTitle")}
        body={t("categories.preset.newBody")}
        initial=""
        submit={t("categories.preset.create")}
        onClose={() => setPending(null)}
        onSubmit={(name) => run(categoriesApi.createPreset(name), t("categories.preset.created", { name }))}
      />
      <NameDialog
        open={pending?.kind === "renameSet"}
        title={t("categories.preset.renameTitle")}
        initial={pending?.kind === "renameSet" ? presetName(pending.preset) : ""}
        submit={t("common.save")}
        onClose={() => setPending(null)}
        onSubmit={(name) =>
          pending?.kind === "renameSet" ? run(categoriesApi.renamePreset(pending.preset.id, name), t("categories.preset.renamed")) : Promise.resolve(false)
        }
      />
    </>
  );
}

interface ItemProps {
  row: CategoryRow;
  first: boolean;
  last: boolean;
  onUp: () => void;
  onDown: () => void;
  onEdit: () => void;
  onDelete: () => void;
}

function CategoryItem({ row, first, last, onUp, onDown, onEdit, onDelete }: ItemProps) {
  const { t } = useTranslation();
  const display = useDisplayName();
  const name = display(row);
  const detail =
    row.method !== "rule"
      ? row.description
      : row.kinds.length
        ? row.kinds.map((k) => t(`categories.fileKinds.${k}`)).join(t("categories.listSeparator"))
        : row.system
          ? t(`categories.row.systemNote.${row.id}`)
          : t("categories.row.noKinds");
  return (
    <li className="flex items-center gap-3 px-5 py-3">
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <CategoryLabel id={row.id} className="font-medium" />
          {row.builtin && row.folderName && (
            <Badge variant="outline" className="font-normal text-muted-foreground">
              {t("categories.row.customName")}
            </Badge>
          )}
          {row.system && (
            <Badge variant="outline" className="font-normal text-muted-foreground">
              {t("categories.row.system")}
            </Badge>
          )}
        </div>
        {/* AI descriptions are English: they're what the model reads. */}
        <p className="mt-0.5 line-clamp-2 text-sm text-muted-foreground" {...(row.method !== "rule" && { lang: "en", dir: "ltr" })}>
          {detail}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        <Button variant="ghost" size="icon-sm" disabled={first} onClick={onUp} aria-label={t("categories.row.moveUp", { name })}>
          <ArrowUp className="size-4" aria-hidden />
        </Button>
        <Button variant="ghost" size="icon-sm" disabled={last} onClick={onDown} aria-label={t("categories.row.moveDown", { name })}>
          <ArrowDown className="size-4" aria-hidden />
        </Button>
        <Button variant="ghost" size="icon-sm" onClick={onEdit} aria-label={t("categories.row.edit", { name })}>
          <Pencil className="size-4" aria-hidden />
        </Button>
        {!row.system && (
          <Button variant="ghost" size="icon-sm" onClick={onDelete} aria-label={t("categories.row.delete", { name })} className="hover:text-destructive">
            <Trash2 className="size-4" aria-hidden />
          </Button>
        )}
      </div>
    </li>
  );
}
