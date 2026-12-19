import { useId, useState, type FormEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { LoaderCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { MAX_CATEGORY_DESCRIPTION, MAX_CATEGORY_NAME, type CategoryInput, type CategoryRow, type FileKind, type Method } from "@/lib/api";
import { formatNumber } from "@/lib/format";
import { cn } from "@/lib/utils";
import { FILE_KINDS, useDisplayName } from "./names";

const fieldClass =
  "w-full rounded-lg border border-input bg-transparent px-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 aria-invalid:border-destructive";

interface EditorProps {
  /** Open with this category (edit) or with a group to add to. */
  target: { row: CategoryRow } | { method: Method } | null;
  rows: CategoryRow[];
  onClose: () => void;
  /** Resolves true when saved (the dialog then closes). */
  onSave: (input: CategoryInput) => Promise<boolean>;
}

export function CategoryEditor({ target, rows, onClose, onSave }: EditorProps) {
  const [busy, setBusy] = useState(false);
  return (
    <Dialog open={target !== null} onOpenChange={(o) => !o && !busy && onClose()}>
      <DialogContent className="max-w-lg">
        {/* Mounted on each open, so the fields start from the category. */}
        {target && <EditorForm target={target} rows={rows} onClose={onClose} onSave={onSave} busy={busy} setBusy={setBusy} />}
      </DialogContent>
    </Dialog>
  );
}

function EditorForm({
  target,
  rows,
  onClose,
  onSave,
  busy,
  setBusy,
}: Omit<EditorProps, "target"> & {
  target: NonNullable<EditorProps["target"]>;
  busy: boolean;
  setBusy: (b: boolean) => void;
}) {
  const { t } = useTranslation();
  const display = useDisplayName();
  const nameId = useId();
  const descId = useId();
  const row = "row" in target ? target.row : null;
  const method: Method = row?.method ?? ("method" in target ? target.method : "text");
  const translated = row?.builtin ? t(`categories.names.${row.id}`, { defaultValue: row.id }) : "";

  const [name, setName] = useState(row?.folderName ?? "");
  const [description, setDescription] = useState(row?.description ?? "");
  const [kinds, setKinds] = useState<FileKind[]>(row?.kinds ?? []);
  const [tried, setTried] = useState(false);

  const cleanName = name.trim().replace(/\s+/g, " ");
  const effective = (cleanName || translated).toLocaleLowerCase();
  const errors = {
    name:
      !cleanName && !row?.builtin
        ? t("categories.editor.nameRequired")
        : rows.some((r) => r.id !== row?.id && display(r).toLocaleLowerCase() === effective)
          ? t("categories.editor.nameTaken")
          : null,
    description: method !== "rule" && !description.trim() ? t("categories.editor.descriptionRequired") : null,
    kinds: method === "rule" && !row?.builtin && kinds.length === 0 ? t("categories.editor.kindsRequired") : null,
  };
  const invalid = Object.values(errors).some(Boolean);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setTried(true);
    if (invalid) {
      // Take the user to the first field that needs fixing.
      const first = errors.name ? nameId : errors.description ? descId : `${descId}-${FILE_KINDS[0]}`;
      document.getElementById(first)?.focus();
      return;
    }
    if (busy) return;
    setBusy(true);
    const saved = await onSave({
      id: row?.id ?? null,
      method,
      description: description.trim(),
      kinds,
      folderName: cleanName || null,
    });
    setBusy(false);
    if (saved) onClose();
  };

  const owner = (kind: FileKind) => rows.find((r) => r.method === "rule" && r.id !== row?.id && r.kinds.includes(kind));
  const show = (key: keyof typeof errors) => tried && errors[key];

  return (
    <form onSubmit={(e) => void submit(e)} noValidate className="grid gap-5">
      <DialogHeader>
        <DialogTitle>{row ? t("categories.editor.editTitle", { name: display(row) }) : t("categories.editor.addTitle")}</DialogTitle>
        <DialogDescription>{t(`categories.groups.${method}.hint`)}</DialogDescription>
      </DialogHeader>

      <Field
        id={nameId}
        label={t("categories.editor.name")}
        hint={row?.builtin ? t("categories.editor.nameBuiltinHint", { name: translated }) : t("categories.editor.addBody")}
        error={show("name")}
      >
        <input
          id={nameId}
          name="folder-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={translated || undefined}
          maxLength={MAX_CATEGORY_NAME}
          autoComplete="off"
          dir={name ? "auto" : undefined}
          aria-invalid={Boolean(show("name"))}
          aria-describedby={`${nameId}-hint${show("name") ? ` ${nameId}-error` : ""}`}
          className={cn(fieldClass, "h-9")}
        />
      </Field>

      {method !== "rule" ? (
        <Field
          id={descId}
          label={t("categories.editor.description")}
          hint={t("categories.editor.descriptionHint")}
          error={show("description")}
          extra={
            <span className="tabular text-xs text-muted-foreground">
              {t("categories.editor.chars", {
                n: formatNumber(description.length),
                max: formatNumber(MAX_CATEGORY_DESCRIPTION),
              })}
            </span>
          }
        >
          {/* The AI reads English, so this field is always English and left-to-right. */}
          <textarea
            id={descId}
            name="description"
            lang="en"
            dir="ltr"
            rows={4}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder={t("categories.editor.descriptionPlaceholder")}
            maxLength={MAX_CATEGORY_DESCRIPTION}
            aria-invalid={Boolean(show("description"))}
            aria-describedby={`${descId}-hint${show("description") ? ` ${descId}-error` : ""}`}
            className={cn(fieldClass, "min-h-24 resize-y py-2 leading-relaxed")}
          />
        </Field>
      ) : (
        <fieldset aria-describedby={`${descId}-hint${show("kinds") ? ` ${descId}-error` : ""}`}>
          <legend className="text-sm font-medium">{t("categories.editor.kinds")}</legend>
          <p id={`${descId}-hint`} className="mt-1 text-sm text-muted-foreground text-pretty">
            {t("categories.editor.kindsHint")}
          </p>
          <ul className="mt-3 grid gap-x-4 gap-y-2 sm:grid-cols-2">
            {FILE_KINDS.map((kind) => {
              const other = owner(kind);
              const id = `${descId}-${kind}`;
              return (
                <li key={kind} className="flex items-start gap-2">
                  <Checkbox
                    id={id}
                    checked={kinds.includes(kind)}
                    onCheckedChange={(c) => setKinds((ks) => (c === true ? [...ks, kind] : ks.filter((k) => k !== kind)))}
                    className="mt-0.5"
                  />
                  <label htmlFor={id} className="min-w-0 text-sm leading-snug">
                    {t(`categories.fileKinds.${kind}`)}
                    {other && !kinds.includes(kind) && (
                      <span className="block truncate text-xs text-muted-foreground">
                        {t("categories.editor.kindsNowIn", {
                          name: display(other),
                        })}
                      </span>
                    )}
                  </label>
                </li>
              );
            })}
          </ul>
          {show("kinds") && (
            <p id={`${descId}-error`} className="mt-2 text-sm text-destructive">
              {errors.kinds}
            </p>
          )}
        </fieldset>
      )}

      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={busy}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" aria-disabled={busy} className="gap-2">
          {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
          {row ? t("common.save") : t("categories.editor.add")}
        </Button>
      </DialogFooter>
    </form>
  );
}

function Field({
  id,
  label,
  hint,
  error,
  extra,
  children,
}: {
  id: string;
  label: string;
  hint: string;
  error: string | null | false;
  extra?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="grid gap-1.5">
      <div className="flex items-baseline justify-between gap-3">
        <label htmlFor={id} className="text-sm font-medium">
          {label}
        </label>
        {extra}
      </div>
      {children}
      <p id={`${id}-hint`} className="text-sm text-muted-foreground text-pretty">
        {hint}
      </p>
      {error && (
        <p id={`${id}-error`} className="text-sm text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}

interface ConfirmProps {
  open: boolean;
  title: string;
  body: string;
  confirm: string;
  destructive?: boolean;
  onClose: () => void;
  onConfirm: () => Promise<unknown>;
}

export function ConfirmDialog({ open, title, body, confirm, destructive = true, onClose, onConfirm }: ConfirmProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    await onConfirm();
    setBusy(false);
    onClose();
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && !busy && onClose()}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{body}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </Button>
          <Button variant={destructive ? "destructive" : "default"} onClick={() => void run()} disabled={busy} className="gap-2">
            {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
            {confirm}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

interface NameProps {
  open: boolean;
  title: string;
  body?: string;
  initial: string;
  submit: string;
  onClose: () => void;
  /** Resolves true when done (the dialog then closes). */
  onSubmit: (name: string) => Promise<boolean>;
}

export function NameDialog(props: NameProps) {
  const [busy, setBusy] = useState(false);
  return (
    <Dialog open={props.open} onOpenChange={(o) => !o && !busy && props.onClose()}>
      <DialogContent className="max-w-md">{props.open && <NameForm {...props} busy={busy} setBusy={setBusy} />}</DialogContent>
    </Dialog>
  );
}

function NameForm({ title, body, initial, submit, onClose, onSubmit, busy, setBusy }: NameProps & { busy: boolean; setBusy: (b: boolean) => void }) {
  const { t } = useTranslation();
  const id = useId();
  const [name, setName] = useState(initial);
  const clean = name.trim();
  const go = async (e: FormEvent) => {
    e.preventDefault();
    if (!clean) {
      document.getElementById(id)?.focus();
      return;
    }
    if (busy) return;
    setBusy(true);
    const ok = await onSubmit(clean);
    setBusy(false);
    if (ok) onClose();
  };
  return (
    <form onSubmit={(e) => void go(e)} className="grid gap-5">
      <DialogHeader>
        <DialogTitle>{title}</DialogTitle>
        {body && <DialogDescription>{body}</DialogDescription>}
      </DialogHeader>
      <div className="grid gap-1.5">
        <label htmlFor={id} className="text-sm font-medium">
          {t("categories.preset.nameLabel")}
        </label>
        <input
          id={id}
          name="set-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("categories.preset.namePlaceholder")}
          maxLength={MAX_CATEGORY_NAME}
          autoComplete="off"
          dir={name ? "auto" : undefined}
          className={cn(fieldClass, "h-9")}
        />
      </div>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={busy}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" aria-disabled={busy} className="gap-2">
          {busy && <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" aria-hidden />}
          {submit}
        </Button>
      </DialogFooter>
    </form>
  );
}
