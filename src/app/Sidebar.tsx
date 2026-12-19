import { Link, useRouterState } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { motion } from "motion/react";
import { PanelLeftClose, PanelLeftOpen, Lock } from "lucide-react";
import { Logo } from "@/components/Logo";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { NAV_ITEMS, type NavItem } from "./nav";
import { useEndSide } from "@/hooks/useDirection";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);

export function Sidebar({ collapsed, onToggle }: { collapsed: boolean; onToggle: () => void }) {
  const { t } = useTranslation();
  const ToggleIcon = collapsed ? PanelLeftOpen : PanelLeftClose;

  return (
    <aside
      className={cn(
        "glass relative z-20 flex h-full shrink-0 flex-col border-e border-sidebar-border bg-sidebar transition-[width] duration-300 ease-out",
        collapsed ? "w-[4.25rem]" : "w-60",
      )}
    >
      <div className={cn("flex h-16 items-center gap-2.5 px-4", collapsed && "justify-center px-0")}>
        <Logo className="size-8 shrink-0" />
        {!collapsed && (
          <span translate="no" className="truncate text-[1.05rem] font-semibold tracking-tight text-brand-ink">
            {t("app.name")}
          </span>
        )}
      </div>

      <nav aria-label={t("nav.label")} className="flex flex-1 flex-col gap-6 overflow-y-auto px-3 py-2">
        <NavGroup items={NAV_ITEMS.filter((i) => i.group === "main")} collapsed={collapsed} />
        <NavGroup items={NAV_ITEMS.filter((i) => i.group === "secondary")} collapsed={collapsed} />
      </nav>

      <div className={cn("flex items-center gap-2 border-t border-sidebar-border p-3", collapsed && "flex-col")}>
        <Tooltip>
          <TooltipTrigger asChild>
            <span
              tabIndex={0}
              className={cn(
                "inline-flex min-w-0 items-center gap-1.5 rounded-full bg-success/12 px-2.5 py-1 text-xs font-medium text-success",
                collapsed && "px-1.5",
              )}
            >
              <Lock className="size-3.5 shrink-0" aria-hidden />
              {collapsed ? <span className="sr-only">{t("app.offlineBadge")}</span> : <span className="truncate">{t("app.offlineBadge")}</span>}
            </span>
          </TooltipTrigger>
          <TooltipContent side="top">{t("app.offlineBadgeHint")}</TooltipContent>
        </Tooltip>
        <button
          type="button"
          onClick={onToggle}
          aria-label={collapsed ? t("nav.expand") : t("nav.collapse")}
          aria-expanded={!collapsed}
          className="ms-auto grid size-8 place-items-center rounded-lg text-muted-foreground transition-colors hover:bg-sidebar-active hover:text-foreground"
        >
          <ToggleIcon className="flip-rtl size-4" aria-hidden />
        </button>
      </div>
    </aside>
  );
}

function NavGroup({ items, collapsed }: { items: NavItem[]; collapsed: boolean }) {
  const { t } = useTranslation();
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const endSide = useEndSide();

  return (
    <ul className="flex flex-col gap-0.5">
      {items.map((item) => {
        const index = NAV_ITEMS.indexOf(item) + 1;
        const active = item.to === "/" ? pathname === "/" : pathname.startsWith(item.to);
        const label = t(`nav.${item.key}`);
        const link = (
          <Link
            to={item.to}
            aria-current={active ? "page" : undefined}
            aria-keyshortcuts={`${isMac ? "Meta" : "Control"}+${index}`}
            className={cn(
              "group relative flex h-10 items-center gap-3 rounded-xl px-3 text-sm font-medium text-sidebar-foreground transition-colors",
              "hover:bg-sidebar-active/70 hover:text-foreground",
              active && "text-foreground",
              collapsed && "justify-center px-0",
            )}
          >
            {active && (
              <motion.span
                layoutId="nav-active"
                className="absolute inset-0 rounded-xl bg-sidebar-active shadow-soft"
                transition={{ type: "spring", stiffness: 500, damping: 40 }}
              />
            )}
            <item.icon
              className={cn("relative size-[1.15rem] shrink-0", active ? "text-brand" : "text-muted-foreground group-hover:text-foreground")}
              aria-hidden
            />
            {collapsed ? <span className="sr-only">{label}</span> : <span className="relative truncate">{label}</span>}
            {!collapsed && (
              <kbd className="relative ms-auto hidden text-[0.7rem] text-muted-foreground/70 tabular group-hover:inline">
                {isMac ? "⌘" : "Ctrl+"}
                {index}
              </kbd>
            )}
          </Link>
        );
        return (
          <li key={item.to}>
            {collapsed ? (
              <Tooltip>
                <TooltipTrigger asChild>{link}</TooltipTrigger>
                <TooltipContent side={endSide}>{label}</TooltipContent>
              </Tooltip>
            ) : (
              link
            )}
          </li>
        );
      })}
    </ul>
  );
}
