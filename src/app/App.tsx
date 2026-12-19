import { useEffect } from "react";
import { RouterProvider } from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Direction } from "radix-ui";
import { MotionConfig } from "motion/react";
import { Toaster } from "sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useSettings } from "@/stores/settings";
import { useApplyTheme } from "@/lib/theme";
import { useDirection } from "@/hooks/useDirection";
import { router } from "./router";
import { useNativeShell } from "./useNativeShell";
import { Splash } from "./Splash";
import { SetupWizard } from "@/features/setup/SetupWizard";
import { subscribeDownloads } from "@/stores/downloads";
import { subscribeAnalysis } from "@/features/sort/analysis";
import { subscribeMoves } from "@/features/sort/moves";
import { subscribeTransfer } from "@/features/showcase/transfer";
import { subscribeFaces } from "@/features/showcase/faces";

const queryClient = new QueryClient({
  defaultOptions: { queries: { refetchOnWindowFocus: false, retry: 1 } },
});

export function App() {
  const { loaded, load, settings } = useSettings();
  const dir = useDirection();
  useApplyTheme(settings.theme);
  useNativeShell();

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const offs = [subscribeDownloads(), subscribeAnalysis(), subscribeMoves(), subscribeTransfer(), subscribeFaces()];
    return () => offs.forEach((off) => void off.then((fn) => fn()));
  }, []);

  return (
    <QueryClientProvider client={queryClient}>
      <MotionConfig reducedMotion="user">
      <Direction.Provider dir={dir}>
        <TooltipProvider delayDuration={300}>
          {!loaded ? <Splash /> : settings.setupComplete ? <RouterProvider router={router} /> : <SetupWizard />}
          <Toaster
            dir={dir}
            position={dir === "rtl" ? "bottom-left" : "bottom-right"}
            theme={settings.theme}
            richColors
            closeButton
          />
        </TooltipProvider>
      </Direction.Provider>
      </MotionConfig>
    </QueryClientProvider>
  );
}
