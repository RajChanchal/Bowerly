import { memo, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Check, Pin } from "lucide-react";
import { FileKindIcon } from "@/components/FileKindIcon";
import type { ListedFile } from "@/lib/api";
import { thumbSize, useThumb } from "./thumbs";
import { useFileActions } from "./actions";
import { useDragOut } from "./drag";
import { FileContextMenu, FileMenuButton } from "./FileMenu";
import { cn } from "@/lib/utils";

const GAP = 12;
/** File name line under each tile. */
const LABEL = 28;

export function Thumb({ file, size, className, fit = "cover" }: { file: ListedFile; size: number; className?: string; fit?: "cover" | "contain" }) {
  const thumb = useThumb(file, size, fit === "contain" ? 0 : 120);
  const [loaded, setLoaded] = useState(false);
  if (thumb.data)
    return (
      <img
        src={thumb.data}
        alt=""
        width={size}
        height={size}
        draggable={false}
        decoding="async"
        onLoad={() => setLoaded(true)}
        className={cn(
          "size-full transition-opacity duration-200 motion-reduce:transition-none",
          fit === "cover" ? "object-cover" : "object-contain",
          loaded ? "opacity-100" : "opacity-0",
          className,
        )}
      />
    );
  const waiting = thumb.isPending || thumb.isFetching;
  return (
    <span className={cn("grid size-full place-items-center", waiting && "animate-pulse motion-reduce:animate-none", className)}>
      <FileKindIcon kind={file.kind} className={fit === "contain" ? "size-20 rounded-3xl" : "size-12 rounded-2xl"} iconClassName={fit === "contain" ? "size-9" : "size-6"} />
    </span>
  );
}

interface TileProps {
  file: ListedFile;
  size: number;
  selected: boolean;
  selecting: boolean;
  onActivate: (file: ListedFile, e: MouseEvent) => void;
  onToggle: (file: ListedFile, e: MouseEvent) => void;
}

const Tile = memo(function Tile({ file, size, selected, selecting, onActivate, onToggle }: TileProps) {
  const { t } = useTranslation();
  const { pinned } = useFileActions();
  const drag = useDragOut(file);
  const missing = !!file.missing;
  return (
    <FileContextMenu file={file}>
      <div role="listitem" className="group relative min-w-0" style={{ width: size }}>
        <button
          type="button"
          {...drag}
          onClick={(e) => !missing && onActivate(file, e)}
          aria-label={
            missing
              ? t("showcase.missingFile", { name: file.name })
              : selecting
                ? t("showcase.select", { name: file.name })
                : t("showcase.previewFile", { name: file.name })
          }
          aria-pressed={selecting && !missing ? selected : undefined}
          aria-disabled={missing || undefined}
          title={file.relPath}
          className={cn(
            "relative block w-full touch-manipulation overflow-hidden rounded-xl border bg-muted/60 outline-none select-none transition-[box-shadow,border-color] focus-visible:ring-[3px] focus-visible:ring-ring/60",
            missing ? "cursor-default border-dashed" : "hover:border-brand/50",
            selected && "border-brand ring-2 ring-brand",
          )}
          style={{ height: size }}
        >
          {missing ? (
            <span className="grid size-full place-items-center opacity-60">
              <FileKindIcon kind={file.kind} className="size-12 rounded-2xl grayscale" iconClassName="size-6" />
            </span>
          ) : (
            <Thumb file={file} size={thumbSize(size)} />
          )}
          {selected && <span aria-hidden className="absolute inset-0 bg-brand/15" />}
          {missing && (
            <span className="absolute inset-x-2 bottom-2 rounded-md border border-warning/60 bg-background/90 px-2 py-1 text-xs font-medium text-foreground shadow-sm">
              {t("showcase.missing")}
            </span>
          )}
          {pinned.has(file.pathText) && (
            <span className="absolute bottom-2 end-2 grid size-6 place-items-center rounded-full bg-black/45 text-white backdrop-blur-sm">
              <Pin className="size-3.5" aria-hidden />
              <span className="sr-only">{t("showcase.pinnedMark")}</span>
            </span>
          )}
        </button>
        {!missing && (
          <button
            type="button"
            onClick={(e) => onToggle(file, e)}
            aria-label={t("showcase.select", { name: file.name })}
            aria-pressed={selected}
            className={cn(
              "absolute start-2 top-2 grid size-7 touch-manipulation place-items-center rounded-full border-2 shadow-sm outline-none transition-opacity focus-visible:opacity-100 focus-visible:ring-[3px] focus-visible:ring-ring/60",
              selected
                ? "border-brand bg-brand text-primary-foreground opacity-100"
                : "border-white/90 bg-black/25 text-transparent backdrop-blur-sm",
              !selected && !selecting && "opacity-0 group-hover:opacity-100",
            )}
          >
            <Check className="size-4" strokeWidth={3} aria-hidden />
          </button>
        )}
        <FileMenuButton
          file={file}
          className="absolute end-2 top-2 bg-black/35 text-white opacity-0 shadow-sm backdrop-blur-sm group-hover:opacity-100 hover:bg-black/55"
        />
        <p className="mt-1.5 truncate px-0.5 text-xs text-muted-foreground" style={{ height: LABEL - 6 }}>
          <bdi className="filename">{file.name}</bdi>
        </p>
      </div>
    </FileContextMenu>
  );
});

/** Top of `el` within the scrolling `main`, in its scroll coordinates. */
function offsetIn(el: HTMLElement, scroller: HTMLElement) {
  return el.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
}

/**
 * Virtualized photo grid. It scrolls with the page (the app's `main`), so the
 * toolbar above scrolls away and the selection bar below stays sticky.
 */
export function Grid({
  files,
  tile,
  selected,
  onActivate,
  onToggle,
}: {
  files: ListedFile[];
  tile: number;
  selected: ReadonlySet<string>;
  onActivate: (file: ListedFile, e: MouseEvent) => void;
  onToggle: (file: ListedFile, e: MouseEvent) => void;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [margin, setMargin] = useState(0);
  const scroller = () => document.getElementById("main");

  useLayoutEffect(() => {
    const el = ref.current;
    const main = scroller();
    if (!el || !main) return;
    const measure = () => {
      setWidth(el.clientWidth);
      setMargin(offsetIn(el, main));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const cols = Math.max(1, Math.floor((width + GAP) / (tile + GAP)));
  const size = width ? Math.floor((width - GAP * (cols - 1)) / cols) : tile;
  const rows = Math.ceil(files.length / cols);
  const rowHeight = size + LABEL + GAP;

  // eslint-disable-next-line react-hooks/incompatible-library -- rows re-render from props; no memoized consumers
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: scroller,
    estimateSize: () => rowHeight,
    overscan: 3,
    scrollMargin: margin,
  });
  useEffect(() => virtualizer.measure(), [rowHeight, virtualizer]);

  const selecting = selected.size > 0;
  return (
    <div ref={ref} role="list" aria-label={t("showcase.gridLabel")} className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((row) => (
        <div
          key={row.key}
          role="none"
          className="absolute inset-x-0 top-0 flex"
          style={{ gap: GAP, transform: `translateY(${row.start - margin}px)`, height: rowHeight }}
        >
          {files.slice(row.index * cols, row.index * cols + cols).map((f) => (
            <Tile
              key={f.pathText}
              file={f}
              size={size}
              selected={selected.has(f.pathText)}
              selecting={selecting}
              onActivate={onActivate}
              onToggle={onToggle}
            />
          ))}
        </div>
      ))}
    </div>
  );
}
