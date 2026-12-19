import { useQuery } from "@tanstack/react-query";
import { setupApi } from "@/lib/api";

export const useHardware = () => useQuery({ queryKey: ["hardware"], queryFn: setupApi.hardware, staleTime: 60_000 });
export const useCatalog = () => useQuery({ queryKey: ["catalog"], queryFn: setupApi.catalog });
