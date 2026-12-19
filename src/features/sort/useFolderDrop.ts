import { useEffect, useState } from "react";
import { isTauri } from "@/lib/api";

/**
 * Native OS drag-and-drop of folders onto the window. With Tauri's
 * `dragDropEnabled`, the webview receives real absolute paths (HTML5 drop
 * events never expose them), so we listen to the webview event instead.
 */
export function useFolderDrop(onDrop: (paths: string[]) => void, ignore?: () => boolean) {
  const [hovering, setHovering] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void import("@tauri-apps/api/webview").then(async ({ getCurrentWebview }) => {
      const off = await getCurrentWebview().onDragDropEvent((event) => {
        const p = event.payload;
        // Our own files being dragged out of the window aren't a drop.
        if (ignore?.()) return setHovering(false);
        if (p.type === "enter" || p.type === "over") setHovering(true);
        else if (p.type === "leave") setHovering(false);
        else if (p.type === "drop") {
          setHovering(false);
          if (p.paths.length) onDrop(p.paths);
        }
      });
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [onDrop, ignore]);

  return hovering;
}
