import { memo, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Check, Pin } from "lucide-react";
import { FileKindIcon } from "@/components/FileKindIcon";
import type { ListedFile } from "@/lib/api";
import { formatBytes, formatDateTime } from "@/lib/format";
import { cn } from "@/lib/utils";
import { CategoryLabel } from "@/features/sort/CategoryLabel";
import { Thumb } from "./Grid";
import { thumbSize } from "./thumbs";
import { useFileActions } from "./actions";
import { useDragOut } from "./drag";
import { FileContextMenu, FileMenuButton } from "./FileMenu";

const ROW = 60;

/** Folder part of a path, for the second line. */
const folderOf = (f: ListedFile) => {
  const p = f.relPath;
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return i > 0 ? p.slice(0, i) : "";
};

interface RowProps {
  file: ListedFile;
  selected: boolean;
  selecting: boolean;
  onActivate: (file: ListedFile, e: MouseEvent) => void;
  onToggle: (file: ListedFile, e: MouseEvent) => void;
}

const Row = memo(function Row({ file, selected, selecting, onActivate, onToggle }: RowProps) {
  const { t } = useTranslation();
  const { pinned } = useFileActions();
  const drag = useDragOut(file);
  const missing = !!file.missing;
  const folder = folderOf(file);
  const when = file.at ?? file.modifiedMs;
  return (
    <FileContextMenu file={file}>
      <div
        role="listitem"
        className={cn(
          "group flex h-full items-center gap-3 rounded-xl border border-transparent px-2 transition-colors",
          selected ? "border-brand/50 bg-brand-tint/50" : "hover:bg-muted/60",
        )}
      >
        {missing ? (
          <span className="size-7 shrink-0" aria-hidden />
        ) : (
          <button
            type="button"
            onClick={(e) => onToggle(file, e)}
            aria-label={t("showcase.select", { name: file.name })}
            aria-pressed={selected}
            className={cn(
              "grid size-6 shrink-0 touch-manipulation place-items-center rounded-md border-2 outline-none transition-opacity focus-visible:opacity-100 focus-visible:ring-[3px] focus-visible:ring-ring/60",
              selected ? "border-brand bg-brand text-primary-foreground" : "border-input text-transparent",
              !selected && !selecting && "opacity-0 group-hover:opacity-100",
            )}
          >
            <Check className="size-3.5" strokeWidth={3} aria-hidden />
          </button>
        )}
        <button
          type="button"
          {...drag}
          onClick={(e) => !missing && onActivate(file, e)}
          aria-disabled={missing || undefined}
          aria-label={
            missing
              ? t("showcase.missingFile", { name: file.name })
              : selecting
                ? t("showcase.select", { name: file.name })
                : t("showcase.previewFile", { name: file.name })
          }
          aria-pressed={selecting && !missing ? selected : undefined}
          title={file.relPath}
          className="flex min-w-0 flex-1 items-center gap-3 self-stretch rounded-lg text-start outline-none select-none focus-visible:ring-[3px] focus-visible:ring-ring/60"
        >
          <span className="size-11 shrink-0 overflow-hidden rounded-lg border bg-muted/60">
            {missing ? (
              <span className="grid size-full place-items-center opacity-60">
                <FileKindIcon kind={file.kind} className="size-8 rounded-lg grayscale" iconClassName="size-4" />
              </span>
            ) : (
              <Thumb file={file} size={thumbSize(44)} />
            )}
          </span>
          <span className="min-w-0 flex-1">
            <span className={cn("flex items-center gap-1.5 truncate text-sm font-medium", missing && "text-muted-foreground")}>
              <bdi className="filename truncate">{file.name}</bdi>
              {pinned.has(file.pathText) && (
                <>
                  <Pin className="size-3.5 shrink-0 text-brand" aria-hidden />
                  <span className="sr-only">{t("showcase.pinnedMark")}</span>
                </>
              )}
              {missing && (
                <span className="shrink-0 rounded-md border border-warning/60 px-1.5 text-xs font-medium text-foreground">{t("showcase.missing")}</span>
              )}
            </span>
            {folder && (
              <span className="block truncate text-xs text-muted-foreground">
                <bdi className="filename">{folder}</bdi>
              </span>
            )}
          </span>
        </button>
        {file.category && <CategoryLabel id={file.category} className="hidden w-36 shrink-0 text-sm lg:inline-flex" />}
        <span className="hidden w-20 shrink-0 text-end text-sm text-muted-foreground tabular-nums md:block">{formatBytes(file.size)}</span>
        <span className="hidden shrink-0 text-end text-sm whitespace-nowrap text-muted-foreground tabular-nums sm:block">{when ? formatDateTime(when) : ""}</span>
        <FileMenuButton file={file} className="shrink-0 text-muted-foreground opacity-0 group-hover:opacity-100 hover:bg-muted hover:text-foreground" />
      </div>
    </FileContextMenu>
  );
});

/** Virtualized list view, scrolling with the page like the grid. */
export function List({
  files,
  selected,
  onActivate,
  onToggle,
}: {
  files: ListedFile[];
  selected: ReadonlySet<string>;
  onActivate: (file: ListedFile, e: MouseEvent) => void;
  onToggle: (file: ListedFile, e: MouseEvent) => void;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const [margin, setMargin] = useState(0);
  const scroller = () => document.getElementById("main");

  useLayoutEffect(() => {
    const el = ref.current;
    const main = scroller();
    if (!el || !main) return;
    const measure = () => setMargin(el.getBoundingClientRect().top - main.getBoundingClientRect().top + main.scrollTop);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // eslint-disable-next-line react-hooks/incompatible-library -- rows re-render from props; no memoized consumers
  const virtualizer = useVirtualizer({
    count: files.length,
    getScrollElement: scroller,
    estimateSize: () => ROW,
    overscan: 8,
    scrollMargin: margin,
  });
  useEffect(() => virtualizer.measure(), [margin, virtualizer]);

  const selecting = selected.size > 0;
  return (
    <div ref={ref} role="list" aria-label={t("showcase.gridLabel")} className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((item) => {
        const f = files[item.index]!;
        return (
          <div key={f.pathText} role="none" className="absolute inset-x-0 top-0 py-0.5" style={{ height: ROW, transform: `translateY(${item.start - margin}px)` }}>
            <Row file={f} selected={selected.has(f.pathText)} selecting={selecting} onActivate={onActivate} onToggle={onToggle} />
          </div>
        );
      })}
    </div>
  );
}
