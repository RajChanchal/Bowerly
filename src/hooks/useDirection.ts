import { useTranslation } from "react-i18next";
import { getLanguage, type Direction } from "@/i18n";

export function useDirection(): Direction {
  const { i18n } = useTranslation();
  return getLanguage(i18n.language).dir;
}

/** Physical side that points "outward" from the inline-end edge (for Radix `side`). */
export function useEndSide(): "left" | "right" {
  return useDirection() === "rtl" ? "left" : "right";
}
