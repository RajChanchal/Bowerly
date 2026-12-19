import { createHashHistory, createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { AppShell } from "./AppShell";
import { SortPage } from "@/features/sort/SortPage";
import { ShowcasePage } from "@/features/showcase/ShowcasePage";
import { HistoryPage } from "@/features/history/HistoryPage";
import { CategoriesPage } from "@/features/categories/CategoriesPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { HelpPage } from "@/features/help/HelpPage";
import { PrivacyPage } from "@/features/privacy/PrivacyPage";
import { AboutPage } from "@/features/about/AboutPage";

const rootRoute = createRootRoute({ component: AppShell });

// Generic so each route keeps its literal path (typed `navigate`/`Link`).
const page = <P extends string>(path: P, component: () => React.JSX.Element) =>
  createRoute({ getParentRoute: () => rootRoute, path, component });

const routeTree = rootRoute.addChildren([
  page("/", SortPage),
  page("/showcase", ShowcasePage),
  page("/history", HistoryPage),
  page("/categories", CategoriesPage),
  page("/settings", SettingsPage),
  page("/help", HelpPage),
  page("/privacy", PrivacyPage),
  page("/about", AboutPage),
]);

// Hash history: the bundled app is served from a custom protocol with no server-side fallback.
export const router = createRouter({ routeTree, history: createHashHistory() });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
