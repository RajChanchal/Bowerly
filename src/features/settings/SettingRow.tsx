import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

/** A titled group of setting rows; the heading labels the region for screen readers. */
export function SettingsSection({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={`${id}-heading`} className="flex scroll-mt-6 flex-col gap-4" id={id}>
      <h2 id={`${id}-heading`} className="text-sm font-semibold tracking-wide text-muted-foreground uppercase">
        {title}
      </h2>
      {children}
    </section>
  );
}

export function SettingRow({
  icon: Icon,
  title,
  hint,
  labelId,
  children,
  below,
}: {
  icon: LucideIcon;
  title: string;
  hint: ReactNode;
  /** Id of the title element, so the control can point at it with aria-labelledby. */
  labelId: string;
  children?: ReactNode;
  /** Full-width content under the row (e.g. a list). */
  below?: ReactNode;
}) {
  return (
    <div className="rounded-2xl border bg-card p-5 shadow-soft">
      <div className="flex flex-wrap items-center gap-4">
        <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-brand-tint text-brand">
          <Icon className="size-5" aria-hidden />
        </span>
        <div className="min-w-40 flex-1">
          <p id={labelId} className="font-medium">
            {title}
          </p>
          <div className="text-sm text-pretty text-muted-foreground">{hint}</div>
        </div>
        {children}
      </div>
      {below}
    </div>
  );
}
