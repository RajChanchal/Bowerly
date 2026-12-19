import { Fragment, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ContextMenu as Ctx, DropdownMenu as Drop } from "radix-ui";
import { Copy, Ellipsis, ExternalLink, Eye, Files, FolderSearch, HistoryIcon, Pin, PinOff, type LucideIcon } from "lucide-react";
import type { ListedFile } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useFileActions } from "./actions";
import { useShowcase } from "./store";

const CONTENT =
  "z-50 min-w-[12rem] overflow-hidden rounded-xl border bg-popover p-1 text-popover-foreground shadow-lift data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95 motion-reduce:animate-none";
const ITEM =
  "relative flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 text-sm outline-hidden select-none focus:bg-accent focus:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-muted-foreground";
const SEPARATOR = "-mx-1 my-1 h-px bg-border";

interface Entry {
  key: string;
  icon: LucideIcon;
  label: string;
  run: () => void;
  /** Starts a new group. */
  group?: boolean;
}

/**
 * The file's actions. With several files selected and this one among them,
 * the copy actions apply to the whole selection.
 */
function useEntries(file: ListedFile): Entry[] {
  const { t } = useTranslation();
  const a = useFileActions();
  const selected = useShowcase((s) => s.selected);
  const many = selected.size > 1 && selected.has(file.pathText);
  const targets = () => (many ? [...selected] : [file.pathText]);
  const isPinned = a.pinned.has(file.pathText);
  const out: Entry[] = [];
  if (!file.missing) {
    out.push(
      { key: "preview", icon: Eye, label: t("showcase.actions.preview"), run: () => a.preview(file) },
      { key: "open", icon: ExternalLink, label: t("showcase.open"), run: () => a.open(file) },
      { key: "reveal", icon: FolderSearch, label: t("showcase.reveal"), run: () => a.reveal(file) },
      {
        key: "copyFile",
        icon: Files,
        label: many ? t("showcase.actions.copyFiles", { count: selected.size }) : t("showcase.actions.copyFile"),
        run: () => a.copyFiles(targets()),
        group: true,
      },
    );
  }
  out.push({
    key: "copyPath",
    icon: Copy,
    label: many ? t("showcase.copyPaths") : t("showcase.copyPath"),
    run: () => a.copyPaths(targets()),
    group: !!file.missing,
  });
  if (isPinned) out.push({ key: "unpin", icon: PinOff, label: t("showcase.actions.unpin"), run: () => a.setPinned(file, false), group: true });
  else if (!file.missing) out.push({ key: "pin", icon: Pin, label: t("showcase.actions.pin"), run: () => a.setPinned(file, true), group: true });
  if (a.source === "recent")
    out.push({ key: "forget", icon: HistoryIcon, label: t("showcase.actions.forgetRecent"), run: () => a.forgetRecent(targets()), group: !isPinned && !!file.missing });
  return out;
}

function Items({ file, kind }: { file: ListedFile; kind: "drop" | "ctx" }) {
  const entries = useEntries(file);
  const P = kind === "drop" ? Drop : Ctx;
  return entries.map((e, i) => (
    <Fragment key={e.key}>
      {e.group && i > 0 && <P.Separator className={SEPARATOR} />}
      <P.Item className={ITEM} onSelect={e.run}>
        <e.icon aria-hidden />
        {e.label}
      </P.Item>
    </Fragment>
  ));
}

/** The "⋯" button on a tile or row. */
export function FileMenuButton({ file, className }: { file: ListedFile; className?: string }) {
  const { t } = useTranslation();
  return (
    <Drop.Root modal={false}>
      <Drop.Trigger asChild>
        <button
          type="button"
          aria-label={t("showcase.actions.label", { name: file.name })}
          className={cn(
            "grid size-7 touch-manipulation place-items-center rounded-full outline-none transition-opacity focus-visible:opacity-100 focus-visible:ring-[3px] focus-visible:ring-ring/60 data-[state=open]:opacity-100",
            className,
          )}
        >
          <Ellipsis className="size-4" aria-hidden />
        </button>
      </Drop.Trigger>
      <Drop.Portal>
        <Drop.Content align="end" sideOffset={4} className={CONTENT}>
          <Items file={file} kind="drop" />
        </Drop.Content>
      </Drop.Portal>
    </Drop.Root>
  );
}

/** Right-click (or the context-menu key) on a tile or row: the same actions at the pointer. */
export function FileContextMenu({ file, children }: { file: ListedFile; children: ReactNode }) {
  return (
    <Ctx.Root modal={false}>
      <Ctx.Trigger asChild>{children}</Ctx.Trigger>
      <Ctx.Portal>
        <Ctx.Content className={CONTENT}>
          <Items file={file} kind="ctx" />
        </Ctx.Content>
      </Ctx.Portal>
    </Ctx.Root>
  );
}
