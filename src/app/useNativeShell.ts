import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { api, SHELL_LABEL_KEYS, type ShellLabels } from "@/lib/api";
import { brand } from "@/lib/brand";
import { useSettings } from "@/stores/settings";
import { router } from "./router";

/** Pages a native menu item may open. */
const MENU_ROUTES = new Set(["/about", "/settings"] as const);
type MenuRoute = typeof MENU_ROUTES extends Set<infer R> ? R : never;
const isMenuRoute = (path: string): path is MenuRoute => MENU_ROUTES.has(path as MenuRoute);

/**
 * Keeps the native menus in step with the UI: sends their labels whenever the
 * language changes, and opens the page a menu item (About, Settings…) asks for.
 */
export function useNativeShell() {
  const { t, i18n } = useTranslation();
  const language = i18n.language;

  useEffect(() => {
    const labels = Object.fromEntries(
      SHELL_LABEL_KEYS.map((key) => [key, t(`shell.${key}`, { appName: brand.appName })]),
    ) as ShellLabels;
    api.setShellLabels(labels).catch((e: unknown) => console.warn("native menu labels", e));
  }, [t, language]);

  useEffect(() => {
    const off = api.onShellNavigate((path) => {
      // The pages exist only after the setup wizard; until then the menu items do nothing.
      if (!useSettings.getState().settings.setupComplete || !isMenuRoute(path)) return;
      void router.navigate({ to: path });
    });
    return () => void off.then((fn) => fn());
  }, []);
}
