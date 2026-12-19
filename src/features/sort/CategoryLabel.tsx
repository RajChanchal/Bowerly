import type { LucideIcon } from "lucide-react";
import {
  Archive,
  BookmarkCheck,
  Camera,
  CircleQuestionMark,
  CodeXml,
  Film,
  Files,
  FileText,
  FileType,
  GalleryHorizontalEnd,
  Folder,
  GraduationCap,
  Image,
  MonitorSmartphone,
  Pin,
  Presentation,
  Sheet,
  HeartPulse,
  IdCard,
  Landmark,
  Music,
  Package,
  Receipt,
  Shapes,
  ShieldAlert,
  Signature,
  Trash2,
  Type,
} from "lucide-react";
import { createElement } from "react";
import { useCategoryName } from "./categoryName";
import { KEEP_IN_PLACE, NEEDS_REVIEW } from "@/lib/api";
import { cn } from "@/lib/utils";

const ICONS: Record<string, LucideIcon> = {
  photos: Camera,
  screenshots_useful: BookmarkCheck,
  screenshots_junk: Trash2,
  invoices_receipts: Receipt,
  contracts: Signature,
  bank_tax: Landmark,
  personal_ids: IdCard,
  medical: HeartPulse,
  study_work: GraduationCap,
  other_documents: Files,
  images: Image,
  screenshots: MonitorSmartphone,
  pdfs: FileText,
  documents: FileType,
  spreadsheets: Sheet,
  presentations: Presentation,
  videos: Film,
  audio: Music,
  archives: Archive,
  installers: Package,
  code: CodeXml,
  fonts: Type,
  other_files: Shapes,
  sensitive: ShieldAlert,
  showcase: GalleryHorizontalEnd,
  [NEEDS_REVIEW]: CircleQuestionMark,
  [KEEP_IN_PLACE]: Pin,
};

export function CategoryLabel({ id, className }: { id: string; className?: string }) {
  const name = useCategoryName();
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-1.5", className)}>
      {createElement(ICONS[id] ?? Folder, {
        className: cn(
          "size-4 shrink-0",
          id === NEEDS_REVIEW ? "text-warning" : id === KEEP_IN_PLACE ? "text-muted-foreground" : "text-brand",
        ),
        "aria-hidden": true,
      })}
      <span className="truncate">{name(id)}</span>
    </span>
  );
}
