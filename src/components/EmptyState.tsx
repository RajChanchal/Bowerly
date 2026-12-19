import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { motion } from "motion/react";

export function EmptyState({
  icon: Icon,
  title,
  body,
  action,
}: {
  icon: LucideIcon;
  title: string;
  body: string;
  action?: ReactNode;
}) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, ease: "easeOut" }}
      className="mx-auto flex max-w-md flex-col items-center rounded-2xl border border-dashed bg-card/50 px-8 py-14 text-center"
    >
      <div className="mb-5 grid size-14 place-items-center rounded-2xl bg-brand-tint text-brand shadow-soft">
        <Icon className="size-7" aria-hidden />
      </div>
      <h2 className="text-lg font-semibold text-balance">{title}</h2>
      <p className="mt-2 text-sm text-muted-foreground text-pretty">{body}</p>
      {action && <div className="mt-6">{action}</div>}
    </motion.div>
  );
}
