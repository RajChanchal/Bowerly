import { useDeferredValue, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { FolderSearch, Search, Undo2 } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { FileKindIcon } from "@/components/FileKindIcon";
import { Skeleton } from "@/components/ui/skeleton";
import { formatBytes } from "@/lib/format";
import { errorCode, historyApi, isTauri, type MoveRow } from "@/lib/api";
import { CategoryLabel } from "@/features/sort/CategoryLabel";

const ROW = 60;

/** Parent folder of a path, for display (either separator). */
const parentName = (p: string) => {
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts.length > 1 ? parts[parts.length - 2]! : "";
};

/** The files of one batch, searchable and virtualized (batches can hold 10k+ files). */
export function BatchFiles({ batchId, onUndoFile }: { batchId: string; onUndoFile: (row: MoveRow) => void }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const search = useDeferredValue(query.trim());
  const rows = useQuery({
    queryKey: ["history", "moves", batchId, search],
    queryFn: () => historyApi.moves(batchId, search),
    placeholderData: (prev) => prev,
  });
  const parentRef = useRef<HTMLDivElement>(null);
  const items = rows.data ?? [];
  // eslint-disable-next-line react-hooks/incompatible-library -- rows re-render from props; no memoized consumers
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW,
    overscan: 8,
  });

  return (
    <div>
      <div className="relative border-b p-3">
        <Search className="pointer-events-none absolute start-5.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden />
        <input
          type="search"
          name="batch-search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("history.files.search")}
          aria-label={t("history.files.search")}
          autoComplete="off"
          spellCheck={false}
          className="h-9 w-full rounded-lg border border-input bg-transparent ps-8 pe-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 sm:w-64"
        />
      </div>
      {rows.isPending ? (
        <div className="space-y-2 p-3" aria-busy>
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-10 w-full" />
          ))}
        </div>
      ) : items.length === 0 ? (
        <p className="p-6 text-center text-sm text-muted-foreground">{t("history.files.none")}</p>
      ) : (
        <div ref={parentRef} role="list" aria-label={t("history.files.label")} className="max-h-[min(50vh,28rem)] overflow-auto overscroll-contain">
          <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
            {virtualizer.getVirtualItems().map((v) => {
              const r = items[v.index]!;
              return (
                <div
                  key={r.id}
                  role="listitem"
                  className="absolute inset-x-0 border-b last:border-b-0"
                  style={{ height: ROW, transform: `translateY(${v.start}px)` }}
                >
                  <FileRow row={r} onUndo={() => onUndoFile(r)} />
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

function FileRow({ row, onUndo }: { row: MoveRow; onUndo: () => void }) {
  const { t } = useTranslation();
  const renamed = row.fileName !== row.originalFileName;
  const reveal = async () => {
    try {
      await historyApi.reveal(row.id);
    } catch (e) {
      toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    }
  };
  return (
    <div className="flex h-full items-center gap-3 px-3">
      <FileKindIcon kind={row.fileKind} className="size-8 rounded-lg" iconClassName="size-4" />
      <div className="min-w-0 flex-1">
        <p className="flex min-w-0 items-center gap-2 text-sm">
          <bdi className="filename truncate font-medium" title={row.movedTo}>
            {row.fileName}
          </bdi>
          {row.duplicateAction !== "none" && (
            <Badge variant="outline" className="shrink-0 font-normal">
              {t(`history.files.action.${row.duplicateAction}`)}
            </Badge>
          )}
          {row.status !== "moved" && (
            <Badge variant={row.status === "missing" ? "destructive" : "secondary"} className="shrink-0 font-normal">
              {t(`history.files.status.${row.status}`)}
            </Badge>
          )}
        </p>
        <p className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <CategoryLabel id={row.category} className="max-w-[50%] shrink-0" />
          <span aria-hidden>·</span>
          <span className="shrink-0">{formatBytes(row.fileSize)}</span>
          {renamed && (
            <>
              <span aria-hidden>·</span>
              <span className="min-w-0 truncate">
                {t("history.files.was")} <bdi className="filename">{row.originalFileName}</bdi>
              </span>
            </>
          )}
          {!renamed && parentName(row.movedFrom) && (
            <>
              <span aria-hidden>·</span>
              <span className="min-w-0 truncate">
                {t("history.files.from")} <bdi className="filename">{parentName(row.movedFrom)}</bdi>
              </span>
            </>
          )}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {isTauri() && row.status !== "missing" && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button size="icon" variant="ghost" className="size-8" onClick={() => void reveal()} aria-label={t("history.files.reveal", { name: row.fileName })}>
                <FolderSearch className="size-4" aria-hidden />
              </Button>
            </TooltipTrigger>
            <TooltipContent>{t("history.files.revealShort")}</TooltipContent>
          </Tooltip>
        )}
        {row.status === "moved" && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button size="icon" variant="ghost" className="size-8" onClick={onUndo} aria-label={t("history.files.undo", { name: row.fileName })}>
                <Undo2 className="size-4" aria-hidden />
              </Button>
            </TooltipTrigger>
            <TooltipContent>{t("history.files.undoShort")}</TooltipContent>
          </Tooltip>
        )}
      </div>
    </div>
  );
}
