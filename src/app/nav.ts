import {
  ArrowDownWideNarrow,
  GalleryHorizontalEnd,
  History,
  Tags,
  Settings,
  LifeBuoy,
  ShieldCheck,
  Info,
  type LucideIcon,
} from "lucide-react";

export interface NavItem {
  to: string;
  key: string; // translation key under "nav."
  icon: LucideIcon;
  group: "main" | "secondary";
}

/** Order defines Cmd/Ctrl+1…8 shortcuts. */
export const NAV_ITEMS: NavItem[] = [
  { to: "/", key: "sort", icon: ArrowDownWideNarrow, group: "main" },
  { to: "/showcase", key: "showcase", icon: GalleryHorizontalEnd, group: "main" },
  { to: "/history", key: "history", icon: History, group: "main" },
  { to: "/categories", key: "categories", icon: Tags, group: "main" },
  { to: "/settings", key: "settings", icon: Settings, group: "secondary" },
  { to: "/help", key: "help", icon: LifeBuoy, group: "secondary" },
  { to: "/privacy", key: "privacy", icon: ShieldCheck, group: "secondary" },
  { to: "/about", key: "about", icon: Info, group: "secondary" },
];
