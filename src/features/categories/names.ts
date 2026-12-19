import { useTranslation } from "react-i18next";
import type { CategoryRow, FileKind } from "@/lib/api";

/** Every file kind, in the order the editor lists them. */
export const FILE_KINDS: FileKind[] = [
  "image",
  "pdf",
  "document",
  "spreadsheet",
  "presentation",
  "video",
  "audio",
  "archive",
  "code",
  "font",
  "installer",
  "other",
];

/** The name shown for a category: the user's, else the translated one. */
export function useDisplayName() {
  const { t } = useTranslation();
  return (row: Pick<CategoryRow, "id" | "folderName">) => row.folderName ?? t(`categories.names.${row.id}`, { defaultValue: row.id });
}
