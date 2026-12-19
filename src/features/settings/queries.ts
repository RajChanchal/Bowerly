import { useQuery } from "@tanstack/react-query";
import { storageApi } from "@/lib/api";

/** Sizes of what Bowerly keeps on disk; invalidated after anything that changes them. */
export const useStorageInfo = () => useQuery({ queryKey: ["storage"], queryFn: storageApi.info, staleTime: 0 });
