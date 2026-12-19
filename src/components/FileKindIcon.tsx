import type { LucideIcon } from "lucide-react";
import {
  File,
  FileArchive,
  FileCode,
  FileMusic,
  FileSpreadsheet,
  FileText,
  FileVideoCamera,
  Image,
  Package,
  Presentation,
  Type,
} from "lucide-react";
import type { FileKind } from "@/lib/api";
import { cn } from "@/lib/utils";

/** Icon + tint per file kind. Tints are translucent so they work in both themes. */
const KIND: Record<FileKind, { icon: LucideIcon; tint: string }> = {
  image: { icon: Image, tint: "bg-sky-500/12 text-sky-600 dark:text-sky-300" },
  pdf: { icon: FileText, tint: "bg-rose-500/12 text-rose-600 dark:text-rose-300" },
  document: { icon: FileText, tint: "bg-blue-500/12 text-blue-600 dark:text-blue-300" },
  spreadsheet: { icon: FileSpreadsheet, tint: "bg-emerald-500/12 text-emerald-600 dark:text-emerald-300" },
  presentation: { icon: Presentation, tint: "bg-orange-500/12 text-orange-600 dark:text-orange-300" },
  video: { icon: FileVideoCamera, tint: "bg-violet-500/12 text-violet-600 dark:text-violet-300" },
  audio: { icon: FileMusic, tint: "bg-fuchsia-500/12 text-fuchsia-600 dark:text-fuchsia-300" },
  archive: { icon: FileArchive, tint: "bg-amber-500/14 text-amber-700 dark:text-amber-300" },
  code: { icon: FileCode, tint: "bg-teal-500/12 text-teal-600 dark:text-teal-300" },
  font: { icon: Type, tint: "bg-slate-500/12 text-slate-600 dark:text-slate-300" },
  installer: { icon: Package, tint: "bg-indigo-500/12 text-indigo-600 dark:text-indigo-300" },
  other: { icon: File, tint: "bg-muted text-muted-foreground" },
};

export function FileKindIcon({ kind, className, iconClassName }: { kind: FileKind; className?: string; iconClassName?: string }) {
  const { icon: Icon, tint } = KIND[kind] ?? KIND.other;
  return (
    <span aria-hidden className={cn("grid size-9 shrink-0 place-items-center rounded-xl", tint, className)}>
      <Icon className={cn("size-[1.1rem]", iconClassName)} />
    </span>
  );
}

