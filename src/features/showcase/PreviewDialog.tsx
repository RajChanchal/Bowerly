import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Check, ChevronLeft, ChevronRight, Copy, ExternalLink, Files, FolderSearch, Pin, PinOff, X } from "lucide-react";
import { Dialog as DialogPrimitive } from "radix-ui";
import { Button } from "@/components/ui/button";
import { Dialog, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import type { ListedFile } from "@/lib/api";
import { formatBytes, formatDateTime, formatNumber, isolate } from "@/lib/format";
import { useDirection } from "@/hooks/useDirection";
import { cn } from "@/lib/utils";
import { Thumb } from "./Grid";
import { useFileActions } from "./actions";
import { useDragOut } from "./drag";

/** The large picture; drag it out like a tile. */
function PreviewImage({ file }: { file: ListedFile }) {
  const drag = useDragOut(file);
  return (
    <span {...drag} className="grid size-full min-h-0 cursor-grab place-items-center select-none active:cursor-grabbing">
      <Thumb file={file} size={1600} fit="contain" className="max-h-full" />
    </span>
  );
}

/** Parent folder of a relative path ("" at the top level). */
const folderOf = (rel: string) => rel.split("/").slice(0, -1).join("/");

/** Large preview with ← / → to step through the files shown in the grid. */
export function PreviewDialog({
  files,
  index,
  onIndex,
  onClose,
  selected,
  onToggle,
}: {
  files: ListedFile[];
  index: number | null;
  onIndex: (i: number) => void;
  onClose: () => void;
  selected: ReadonlySet<string>;
  onToggle: (file: ListedFile) => void;
}) {
  const { t } = useTranslation();
  const rtl = useDirection() === "rtl";
  const file = index === null ? null : files[index];
  const open = file !== undefined && file !== null;
  const prev = () => index !== null && index > 0 && onIndex(index - 1);
  const next = () => index !== null && index < files.length - 1 && onIndex(index + 1);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "ArrowLeft") (rtl ? next : prev)();
      else if (e.key === "ArrowRight") (rtl ? prev : next)();
      else if (e.key === " " && file && !(e.target instanceof HTMLButtonElement)) {
        e.preventDefault();
        onToggle(file);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const actions = useFileActions();
  const isSelected = file ? selected.has(file.pathText) : false;
  const folder = file ? folderOf(file.relPath) : "";

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-black/80 backdrop-blur-sm data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:animate-in data-[state=open]:fade-in-0" />
        <DialogPrimitive.Content
          aria-describedby={undefined}
          className="fixed inset-0 z-50 flex flex-col overscroll-contain text-white outline-none data-[state=open]:animate-in data-[state=open]:fade-in-0"
        >
          {file && (
            <>
              <div className="flex items-center gap-3 px-4 pt-4 sm:px-6">
                <div className="min-w-0 flex-1">
                  <DialogTitle className="truncate text-base font-semibold">
                    <bdi className="filename">{file.name}</bdi>
                  </DialogTitle>
                  <DialogDescription className="truncate text-xs text-white/70">
                    {folder && (
                      <>
                        <bdi className="filename">{folder}</bdi>
                        {" · "}
                      </>
                    )}
                    {formatBytes(file.size)}
                    {file.modifiedMs !== null && <> · {formatDateTime(file.modifiedMs)}</>}
                    {" · "}
                    {t("showcase.preview.position", { n: isolate(formatNumber(index! + 1)), total: isolate(formatNumber(files.length)) })}
                  </DialogDescription>
                </div>
                <DialogPrimitive.Close asChild>
                  <Button variant="ghost" size="icon" className="text-white hover:bg-white/15 hover:text-white" aria-label={t("common.close")}>
                    <X aria-hidden />
                  </Button>
                </DialogPrimitive.Close>
              </div>

              <div className="relative flex min-h-0 flex-1 items-center justify-center px-14 py-4 sm:px-20">
                <PreviewImage key={file.pathText} file={file} />
                <NavButton side="start" label={t("showcase.preview.prev")} disabled={index === 0} onClick={prev} />
                <NavButton side="end" label={t("showcase.preview.next")} disabled={index === files.length - 1} onClick={next} />
              </div>

              <div className="flex flex-wrap items-center justify-center gap-2 px-4 pb-5">
                <Button
                  variant={isSelected ? "default" : "secondary"}
                  onClick={() => onToggle(file)}
                  aria-pressed={isSelected}
                >
                  <Check aria-hidden />
                  {isSelected ? t("showcase.selected") : t("showcase.selectOne")}
                </Button>
                <Button variant="secondary" onClick={() => actions.open(file)}>
                  <ExternalLink aria-hidden />
                  {t("showcase.open")}
                </Button>
                <Button variant="secondary" onClick={() => actions.reveal(file)}>
                  <FolderSearch aria-hidden />
                  {t("showcase.reveal")}
                </Button>
                <Button variant="secondary" onClick={() => actions.copyFiles([file.pathText])}>
                  <Files aria-hidden />
                  {t("showcase.actions.copyFile")}
                </Button>
                <Button variant="secondary" onClick={() => actions.copyPaths([file.pathText])}>
                  <Copy aria-hidden />
                  {t("showcase.copyPath")}
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => actions.setPinned(file, !actions.pinned.has(file.pathText))}
                >
                  {actions.pinned.has(file.pathText) ? <PinOff aria-hidden /> : <Pin aria-hidden />}
                  {actions.pinned.has(file.pathText) ? t("showcase.actions.unpin") : t("showcase.actions.pin")}
                </Button>
              </div>
            </>
          )}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </Dialog>
  );
}

function NavButton({ side, label, disabled, onClick }: { side: "start" | "end"; label: string; disabled: boolean; onClick: () => void }) {
  const Icon = side === "start" ? ChevronLeft : ChevronRight;
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      aria-label={label}
      className={cn(
        "absolute top-1/2 grid size-11 -translate-y-1/2 place-items-center rounded-full bg-white/10 text-white outline-none transition-colors hover:bg-white/20 focus-visible:ring-[3px] focus-visible:ring-white/60 disabled:opacity-30",
        side === "start" ? "start-3 sm:start-5" : "end-3 sm:end-5",
      )}
    >
      <Icon className="size-6 flip-rtl" aria-hidden />
    </button>
  );
}
