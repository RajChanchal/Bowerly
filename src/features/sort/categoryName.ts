import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import i18n from "@/i18n";
import { categoriesApi, NEEDS_REVIEW } from "@/lib/api";

export const CATEGORIES_STATE_KEY = ["categoriesState"] as const;

/** The user's categories and presets (Categories page), cached until an edit replaces them. */
export function useCategoriesState() {
  return useQuery({ queryKey: CATEGORIES_STATE_KEY, queryFn: categoriesApi.state, staleTime: Infinity });
}

/**
 * Category display name: the user's own folder name if they gave one, else the
 * translated name of a built-in category, else the id.
 */
export function useCategoryName() {
  const { t } = useTranslation();
  const names = useCategoriesState().data?.names;
  return (id: string) =>
    // Moves made from the Showcase are listed in History under their own label.
    id === "showcase" ? t("showcase.historyCategory") : (names?.[id] ?? t(`categories.names.${id}`, { defaultValue: id }));
}

/**
 * Category id → folder name, in the language picked under Settings → Sorting
 * (the app's language by default). Names the user typed are used as they are.
 * Folders are created with these names; the backend sanitizes them.
 */
export function folderNames(ids: string[], language?: string | null, custom: Record<string, string> = {}): Record<string, string> {
  const t = i18n.getFixedT(language || i18n.language);
  return Object.fromEntries([...ids, NEEDS_REVIEW].map((id) => [id, custom[id] ?? t(`categories.names.${id}`, { defaultValue: id })]));
}
