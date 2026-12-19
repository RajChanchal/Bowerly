import { motion } from "motion/react";
import { Logo } from "@/components/Logo";

export function Splash() {
  return (
    <div className="grid h-full place-items-center" aria-busy="true">
      <motion.div
        initial={{ opacity: 0, scale: 0.92 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={{ duration: 0.4, ease: "easeOut" }}
        className="flex flex-col items-center gap-4"
      >
        <Logo className="size-20" title="Bowerly" />
        <span className="h-1 w-24 overflow-hidden rounded-full bg-muted">
          <motion.span
            className="block h-full w-1/3 rounded-full bg-brand"
            animate={{ x: ["-100%", "300%"] }}
            transition={{ duration: 1.2, repeat: Infinity, ease: "easeInOut" }}
          />
        </span>
      </motion.div>
    </div>
  );
}
