import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import registry from "./languages.json";

export type Direction = "ltr" | "rtl";
export interface LanguageInfo {
  code: string;
  englishName: string;
  nativeName: string;
  dir: Direction;
  intlLocale: string;
  fontStack: string;
  /** Optional display face for headings; defaults to fontStack. */
  headingFontStack?: string;
  reviewStatus: string;
}

export const FALLBACK_LANGUAGE = registry.fallback;
export const LANGUAGES = registry.languages as LanguageInfo[];

// Every src/locales/<code>.json is picked up automatically: no code change per language.
const files = import.meta.glob<{ default: Record<string, unknown> }>("../locales/*.json", {
  eager: true,
});
const resources = Object.fromEntries(
  Object.entries(files).map(([path, mod]) => {
    const code = path.split("/").pop()!.replace(/\.json$/, "");
    const { _meta, ...translation } = mod.default;
    void _meta;
    return [code, { translation }];
  }),
);

export function getLanguage(code: string | null | undefined): LanguageInfo {
  return (
    LANGUAGES.find((l) => l.code === code) ??
    LANGUAGES.find((l) => l.code === FALLBACK_LANGUAGE)!
  );
}

/** Best match for the OS/browser locale, used before the user has chosen. */
export function detectLanguage(): string {
  for (const tag of navigator.languages ?? [navigator.language]) {
    const base = tag.toLowerCase().split("-")[0];
    if (LANGUAGES.some((l) => l.code === base)) return base!;
  }
  return FALLBACK_LANGUAGE;
}

/** Applies lang/dir/font to <html> so CSS logical properties and Radix flip together. */
export function applyDocumentLanguage(code: string) {
  const lang = getLanguage(code);
  const root = document.documentElement;
  root.lang = lang.code;
  root.dir = lang.dir;
  root.style.setProperty("--font-app", lang.fontStack);
  root.style.setProperty("--font-heading-app", lang.headingFontStack ?? lang.fontStack);
}

export async function changeLanguage(code: string) {
  const lang = getLanguage(code);
  await i18n.changeLanguage(lang.code);
  applyDocumentLanguage(lang.code);
}

void i18n.use(initReactI18next).init({
  resources,
  lng: FALLBACK_LANGUAGE,
  fallbackLng: FALLBACK_LANGUAGE,
  interpolation: { escapeValue: false },
  returnNull: false,
});

export default i18n;
