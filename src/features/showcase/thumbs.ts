import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { showcaseApi, type ListedFile } from "@/lib/api";

/** Thumbnail size to ask the backend for (it rounds up to 256/512/1600). */
export const thumbSize = (cssPx: number) => Math.ceil(cssPx * (window.devicePixelRatio || 1));

/**
 * A cached thumbnail URL. Starts only after the tile has stayed on screen a
 * moment, so a fast scroll through thousands of photos doesn't queue them all.
 */
export function useThumb(file: ListedFile, size: number, delay = 120) {
  const [ready, setReady] = useState(delay === 0);
  useEffect(() => {
    if (delay === 0) return;
    const id = window.setTimeout(() => setReady(true), delay);
    return () => window.clearTimeout(id);
  }, [delay]);
  return useQuery({
    queryKey: ["thumb", file.pathText, file.modifiedMs, size > 512 ? 1600 : size > 256 ? 512 : 256],
    queryFn: () => showcaseApi.thumbnail(file.pathText, size),
    enabled: ready,
    staleTime: Infinity,
    gcTime: 5 * 60_000,
    retry: false,
  });
}

