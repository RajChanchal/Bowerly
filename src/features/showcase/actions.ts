import { createContext, useContext, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { errorCode, showcaseApi, type ListedFile } from "@/lib/api";
import { formatNumber, isolate } from "@/lib/format";
import { copyText } from "./clipboard";
import type { ShowcaseSource } from "./store";

const n = (x: number) => isolate(formatNumber(x));

/** True while files are being dragged out, so our own drop zone ignores them. */
let draggingOut = false;
export const isDraggingOut = () => draggingOut;

/** What a file's menu, tile and row can do. One instance per Showcase page. */
export interface FileActions {
  source: ShowcaseSource;
  pinned: ReadonlySet<string>;
  preview: (file: ListedFile) => void;
  open: (file: ListedFile) => void;
  reveal: (file: ListedFile) => void;
  copyPaths: (paths: string[]) => void;
  copyFiles: (paths: string[]) => void;
  setPinned: (file: ListedFile, pinned: boolean) => void;
  forgetRecent: (paths: string[]) => void;
  dragOut: (paths: string[]) => void;
}

export const FileActionsContext = createContext<FileActions | null>(null);

export function useFileActions(): FileActions {
  const a = useContext(FileActionsContext);
  if (!a) throw new Error("useFileActions outside the Showcase");
  return a;
}

export function useFileActionsValue(source: ShowcaseSource, preview: (file: ListedFile) => void): FileActions {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const pinnedQuery = useQuery({ queryKey: ["showcase", "pinned"], queryFn: showcaseApi.pinned, staleTime: Infinity });
  const pinned = useMemo(() => new Set(pinnedQuery.data ?? []), [pinnedQuery.data]);

  return useMemo<FileActions>(() => {
    const fail = (e: unknown) => toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
    const usedChanged = () => void qc.invalidateQueries({ queryKey: ["showcase", "collection", "recent"] });
    return {
      source,
      pinned,
      preview,
      open: (f) => {
        showcaseApi.open(f.pathText).then(usedChanged, fail);
      },
      reveal: (f) => {
        showcaseApi.reveal(f.pathText).catch(fail);
      },
      copyPaths: (paths) => {
        void copyText(paths.join("\n")).then((ok) => {
          if (!ok) return void toast.error(t("showcase.copyFailed"));
          toast.success(paths.length === 1 ? t("showcase.pathCopied") : t("showcase.pathsCopied", { count: paths.length, n: n(paths.length) }));
          showcaseApi.markUsed(paths).then(usedChanged, () => {});
        });
      },
      copyFiles: (paths) => {
        showcaseApi.copyFiles(paths).then(() => {
          toast.success(t("showcase.filesCopied", { count: paths.length, n: n(paths.length) }), { description: t("showcase.filesCopiedHint") });
          usedChanged();
        }, fail);
      },
      setPinned: (f, on) => {
        showcaseApi.pin(f.pathText, on).then(() => {
          toast.success(on ? t("showcase.pinnedToast") : t("showcase.unpinnedToast"));
          void qc.invalidateQueries({ queryKey: ["showcase", "pinned"] });
          void qc.invalidateQueries({ queryKey: ["showcase", "collection", "pinned"] });
        }, fail);
      },
      forgetRecent: (paths) => {
        showcaseApi.forgetRecent(paths).then(() => {
          toast.success(paths.length ? t("showcase.recentRemoved") : t("showcase.recentCleared"));
          void qc.invalidateQueries({ queryKey: ["showcase", "collection", "recent"] });
          void qc.invalidateQueries({ queryKey: ["showcase", "recentFolders"] });
        }, fail);
      },
      dragOut: (paths) => {
        if (draggingOut || paths.length === 0) return;
        draggingOut = true;
        showcaseApi
          .drag(paths)
          .then((dropped) => {
            if (dropped) usedChanged();
          }, fail)
          // The drop event for our own window can arrive just after the drag ends.
          .finally(() => window.setTimeout(() => (draggingOut = false), 300));
      },
    };
  }, [t, qc, source, pinned, preview]);
}
