import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { AlertTriangle, CheckCircle2, FileSearch, LoaderCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { formatPercent } from "@/lib/format";
import { isTauri, setupApi, type LinkOutcome } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useCatalog } from "./queries";

type Status =
  | { kind: "idle" }
  | { kind: "checking"; fraction: number }
  | { kind: "error" }
  | { kind: "done"; out: LinkOutcome };

/**
 * "Use a model already on this computer": the user picks model files (e.g.
 * downloaded for another app); Bowerly checks them and reads them in place.
 */
export function LinkModel({ onLinked, className }: { onLinked: (modelId: string) => void; className?: string }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const { data } = useCatalog();
  const [status, setStatus] = useState<Status>({ kind: "idle" });
  // Files picked so far, kept when the second file of a model is chosen.
  const [picked, setPicked] = useState<string[]>([]);
  const checking = status.kind === "checking";
  const out = status.kind === "done" ? status.out : null;
  const refused = out?.result === "mismatch" || out?.result === "notRecognized";

  useEffect(() => {
    if (!checking) return;
    let unlisten: (() => void) | undefined;
    let live = true;
    void setupApi
      .onLinkProgress((p) =>
        // A late event must not turn a finished result back into "checking".
        setStatus((s) => (s.kind === "checking" ? { kind: "checking", fraction: p.totalBytes > 0 ? p.doneBytes / p.totalBytes : 0 } : s)),
      )
      .then((u) => (live ? (unlisten = u) : u()));
    return () => {
      live = false;
      unlisten?.();
    };
  }, [checking]);

  const choose = async (keep: string[]) => {
    if (checking) return;
    let files: string[] = [];
    if (isTauri()) {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const chosen = await open({ multiple: true, directory: false, title: t("setup.link.dialogTitle") });
      if (!chosen) return;
      files = Array.isArray(chosen) ? chosen : [chosen];
    }
    const all = [...new Set([...keep, ...files])].slice(-16);
    setStatus({ kind: "checking", fraction: 0 });
    try {
      const result = await setupApi.linkModelFiles(all);
      setStatus({ kind: "done", out: result });
      setPicked(result.result === "needsPart" ? all : []);
      if (result.result === "linked" || result.result === "alreadyInstalled") {
        await qc.invalidateQueries({ queryKey: ["catalog"] });
        onLinked(result.modelId);
      }
    } catch {
      setStatus({ kind: "error" });
    }
  };

  const name = (id: string) => data?.models.find((m) => m.id === id)?.name ?? id;

  return (
    <div className={cn("rounded-2xl border border-dashed bg-card/60 p-5", className)}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <p className="min-w-60 flex-1 text-sm text-pretty text-muted-foreground">{t("setup.link.hint")}</p>
        {/* Not disabled while checking, so keyboard focus stays on it. */}
        <Button variant="outline" className="gap-2 aria-disabled:cursor-progress aria-disabled:opacity-60" aria-disabled={checking} onClick={() => void choose([])}>
          <FileSearch className="size-4" aria-hidden />
          {t("setup.link.choose")}
        </Button>
      </div>

      {status.kind === "checking" && (
        <div className="mt-4">
          <Progress value={status.fraction * 100} aria-label={t("setup.link.checkingLabel")} />
          <p className="mt-1.5 flex items-center gap-2 text-xs text-muted-foreground tabular">
            <LoaderCircle className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden />
            {t("setup.link.checking", { percent: formatPercent(status.fraction) })}
          </p>
        </div>
      )}

      <div aria-live="polite">
        {out?.result === "linked" && (
          <p className="mt-4 flex items-start gap-2 text-sm">
            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden />
            <span>
              {t("setup.link.linked", { name: name(out.modelId) })} {t("setup.link.keepNote")}
            </span>
          </p>
        )}
        {out?.result === "alreadyInstalled" && (
          <p className="mt-4 flex items-start gap-2 text-sm">
            <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-success" aria-hidden />
            <span>{t("setup.link.alreadyInstalled", { name: name(out.modelId) })}</span>
          </p>
        )}
        {out?.result === "needsPart" && (
          <div className="mt-4 rounded-xl bg-brand-tint/40 p-3 text-sm">
            <p>{t("setup.link.needsPart", { name: name(out.modelId) })}</p>
            <p className="mt-1 font-mono text-xs wrap-break-word">
              <bdi dir="ltr" translate="no">
                {out.fileName}
              </bdi>
            </p>
            <Button size="sm" className="mt-3" onClick={() => void choose(picked)}>
              {t("setup.link.choosePart")}
            </Button>
          </div>
        )}
        {(status.kind === "error" || refused) && (
          <p className="mt-4 flex items-start gap-2 rounded-xl bg-destructive/10 p-3 text-sm">
            <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
            <span>
              {out?.result === "mismatch"
                ? t("setup.link.mismatch", { name: name(out.modelId) })
                : out?.result === "notRecognized"
                  ? t("setup.link.notRecognized")
                  : t("setup.link.error")}
            </span>
          </p>
        )}
      </div>

      {refused && data && (
        <details className="mt-3 text-sm">
          <summary className="cursor-pointer rounded text-muted-foreground hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none">
            {t("setup.link.whichFiles")}
          </summary>
          <ul className="mt-2 flex flex-col gap-2">
            {data.models.map((m) => (
              <li key={m.id}>
                <span className="font-medium">
                  <bdi translate="no">{m.name}</bdi>
                </span>
                <ul className="mt-0.5 font-mono text-xs text-muted-foreground">
                  {m.files.map((f) => (
                    <li key={f.fileName} className="wrap-break-word">
                      <bdi dir="ltr" translate="no">
                        {f.fileName}
                      </bdi>
                    </li>
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
