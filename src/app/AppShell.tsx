import { useEffect, useState } from "react";
import { Outlet, useNavigate, useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { motion } from "motion/react";
import { Sidebar } from "./Sidebar";
import { NAV_ITEMS } from "./nav";

const NARROW = "(max-width: 900px)";

export function AppShell() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const [userCollapsed, setUserCollapsed] = useState<boolean | null>(null);
  const [narrow, setNarrow] = useState(() => window.matchMedia(NARROW).matches);

  useEffect(() => {
    const mq = window.matchMedia(NARROW);
    const onChange = () => {
      setNarrow(mq.matches);
      setUserCollapsed(null); // let the breakpoint decide again after a resize
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  // Cmd/Ctrl + 1…8 jumps between pages.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;
      const n = Number.parseInt(e.key, 10);
      const item = NAV_ITEMS[n - 1];
      if (item) {
        e.preventDefault();
        void navigate({ to: item.to });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [navigate]);

  const collapsed = userCollapsed ?? narrow;

  // One scroller serves every page: start each page at its top.
  useEffect(() => {
    document.getElementById("main")?.scrollTo({ top: 0 });
  }, [pathname]);

  return (
    <div className="flex h-full overflow-hidden">
      <a
        href="#main"
        // Hash routing: following "#main" would change the route, so focus the content directly.
        onClick={(e) => {
          e.preventDefault();
          document.getElementById("main")?.focus();
        }}
        className="sr-only z-50 rounded-lg bg-card px-3 py-2 shadow-lift focus:not-sr-only focus:absolute focus:start-3 focus:top-3"
      >
        {t("app.skipToContent")}
      </a>
      {/* Soft brand glow behind the content for the "glass" accents to pick up. */}
      <div
        aria-hidden
        className="pointer-events-none fixed inset-0 -z-10 bg-[radial-gradient(60rem_30rem_at_85%_-10%,color-mix(in_oklch,var(--brand)_14%,transparent),transparent),radial-gradient(40rem_24rem_at_10%_110%,color-mix(in_oklch,var(--brand-accent)_10%,transparent),transparent)]"
      />
      <Sidebar collapsed={collapsed} onToggle={() => setUserCollapsed(!collapsed)} />
      {/* `relative`: absolutely positioned bits (sr-only text, Radix's hidden native inputs) stay inside
          this scroller; otherwise they stretch the document and Page Down scrolls the whole shell away. */}
      <main id="main" tabIndex={-1} className="relative min-w-0 flex-1 overflow-y-auto focus:outline-hidden">
        <motion.div
          key={pathname}
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.22, ease: "easeOut" }}
          className="mx-auto w-full max-w-6xl px-6 py-8 sm:px-10 sm:py-10"
        >
          <Outlet />
        </motion.div>
      </main>
    </div>
  );
}
