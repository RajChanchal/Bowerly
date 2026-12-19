import { useRef, type MouseEvent, type PointerEvent } from "react";
import type { ListedFile } from "@/lib/api";
import { useFileActions } from "./actions";
import { useShowcase } from "./store";

/** Pointer travel (px) before a press becomes a drag. */
const THRESHOLD = 6;

/**
 * Drag-out from a tile or row. Pressing and moving starts a native, copy-only
 * drag of the file, or of the whole selection when the file is in it. The
 * click that would follow is swallowed so the drag doesn't also open it.
 */
export function useDragOut(file: ListedFile) {
  const actions = useFileActions();
  const start = useRef<{ x: number; y: number } | null>(null);
  const dragged = useRef(false);
  return {
    onPointerDown: (e: PointerEvent) => {
      dragged.current = false;
      start.current = e.button === 0 && e.pointerType === "mouse" && !file.missing ? { x: e.clientX, y: e.clientY } : null;
    },
    onPointerMove: (e: PointerEvent) => {
      const s = start.current;
      if (!s) return;
      if (!(e.buttons & 1)) {
        start.current = null;
        return;
      }
      if (Math.hypot(e.clientX - s.x, e.clientY - s.y) < THRESHOLD) return;
      start.current = null;
      dragged.current = true;
      const sel = useShowcase.getState().selected;
      actions.dragOut(sel.has(file.pathText) ? [...sel] : [file.pathText]);
    },
    onPointerUp: () => {
      start.current = null;
    },
    onClickCapture: (e: MouseEvent) => {
      if (!dragged.current) return;
      dragged.current = false;
      e.preventDefault();
      e.stopPropagation();
    },
  };
}
