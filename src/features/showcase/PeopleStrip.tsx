import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, LoaderCircle, Pencil, ScanFace, UserRound, X } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FACE_PACK_ID, errorCode, facesApi, type PersonView } from "@/lib/api";
import { formatBytes, formatNumber, isolate } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useDownloads } from "@/stores/downloads";
import { faceJobFinished, personNumbers, useFaceJob } from "./faces";
import { useShowcase } from "./store";

const n = (x: number) => isolate(formatNumber(x));
function useFail() {
  const { t } = useTranslation();
  return (e: unknown) => {
    toast.error(t(`errors.codes.${errorCode(e)}`, { defaultValue: t("errors.generic") }));
  };
}

/** "Person 3" until the user names them. */
function usePersonName() {
  const { t } = useTranslation();
  return (p: PersonView, i: number) => p.name ?? t("showcase.people.unnamed", { n: n(i + 1) });
}

function Avatar({ faceId, className }: { faceId: number; className?: string }) {
  const crop = useQuery({
    queryKey: ["face", faceId],
    queryFn: () => facesApi.faceCrop(faceId),
    staleTime: Infinity,
    retry: false,
  });
  return (
    <span className={cn("grid size-14 shrink-0 place-items-center overflow-hidden rounded-full bg-muted", className)}>
      {crop.data ? (
        <img src={crop.data} alt="" width={56} height={56} className="size-full object-cover" draggable={false} />
      ) : (
        <UserRound className="size-6 text-muted-foreground" aria-hidden />
      )}
    </span>
  );
}

/**
 * Find people by face: download the face finder once, analyse the folder,
 * then click a person to show only their photos.
 */
export function PeopleStrip({ folder, includeSubfolders, present }: { folder: string; includeSubfolders: boolean; present: ReadonlySet<string> }) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const person = useShowcase((s) => s.person);
  const setPerson = useShowcase((s) => s.setPerson);
  const name = usePersonName();
  const fail = useFail();
  const [editing, setEditing] = useState<PersonView | null>(null);

  const pack = useQuery({ queryKey: ["faces", "pack"], queryFn: facesApi.packStatus, staleTime: 60_000 });
  const dl = useDownloads((s) => s.byModel[FACE_PACK_ID]);
  const job = useFaceJob((s) => s.snap);
  const jobHere = job && job.folder === folder ? job : null;
  const running = jobHere !== null && !faceJobFinished(jobHere);

  const people = useQuery({
    queryKey: ["faces", "people", folder],
    queryFn: () => facesApi.people(folder),
    enabled: pack.data?.install.state === "installed",
  });

  // A finished download or face search changes what to show.
  const lastPhase = useRef(dl?.phase);
  useEffect(() => {
    if (dl?.phase !== lastPhase.current && dl?.phase === "completed") void qc.invalidateQueries({ queryKey: ["faces", "pack"] });
    lastPhase.current = dl?.phase;
  }, [dl?.phase, qc]);
  const seenDone = useRef<string | null>(null);
  useEffect(() => {
    if (!jobHere || !faceJobFinished(jobHere) || seenDone.current === jobHere.jobId) return;
    seenDone.current = jobHere.jobId;
    void qc.invalidateQueries({ queryKey: ["faces", "people"] });
    if (jobHere.state === "failed") toast.error(t("showcase.people.failed"));
  }, [jobHere, qc, t]);
  // While searching, refresh the people list now and then so they appear as they're found.
  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => void qc.invalidateQueries({ queryKey: ["faces", "people", folder] }), 4000);
    return () => window.clearInterval(id);
  }, [running, folder, qc]);

  const start = () =>
    facesApi
      .start(folder, includeSubfolders)
      .then((s) => useFaceJob.getState().adopt(s))
      .catch(fail);

  // People in this listing only (the backend also counts photos in skipped subfolders).
  const shown = (people.data ?? [])
    .map((p) => ({ ...p, paths: p.paths.filter((x) => present.has(x)) }))
    .filter((p) => p.paths.length > 0);
  const indexOf = personNumbers(people.data ?? []);

  if (pack.isPending) return null;

  const installed = pack.data?.install.state === "installed";
  const downloading = dl && (dl.phase === "downloading" || dl.phase === "verifying");

  return (
    <section aria-labelledby="people-heading" className="mb-5 rounded-2xl border bg-card p-4 shadow-soft">
      <div className="flex flex-wrap items-center gap-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-brand-tint text-brand">
          <ScanFace className="size-5" aria-hidden />
        </span>
        <div className="min-w-0 flex-1 basis-56">
          <h2 id="people-heading" className="font-semibold">
            {t("showcase.people.title")}
          </h2>
          <p className="text-sm text-muted-foreground text-pretty" aria-live="polite">
            {!installed
              ? t("showcase.people.setupBody", { size: formatBytes(pack.data?.totalSize ?? 0) })
              : running
                ? t("showcase.people.progress", { done: n(jobHere.done), total: n(jobHere.total) })
                : shown.length
                  ? t("showcase.people.pickHint")
                  : t("showcase.people.findBody")}
          </p>
        </div>
        {!installed ? (
          downloading ? (
            <div className="flex w-56 items-center gap-2">
              <Progress
                value={dl.totalBytes ? (dl.receivedBytes / dl.totalBytes) * 100 : 0}
                aria-label={t("showcase.people.downloading")}
                className="flex-1"
              />
              <Button variant="ghost" size="icon" aria-label={t("common.cancel")} onClick={() => void facesApi.cancelPack().catch(fail)}>
                <X aria-hidden />
              </Button>
            </div>
          ) : (
            <Button onClick={() => void facesApi.downloadPack().catch(fail)}>
              <Download aria-hidden />
              {t("showcase.people.download")}
            </Button>
          )
        ) : running ? (
          <div className="flex w-64 items-center gap-2">
            <LoaderCircle className="size-4 shrink-0 animate-spin text-brand motion-reduce:animate-none" aria-hidden />
            <Progress value={jobHere.total ? (jobHere.done / jobHere.total) * 100 : 0} aria-label={t("showcase.people.title")} className="flex-1" />
            <Button variant="outline" onClick={() => void facesApi.cancel(jobHere.jobId)}>
              {t("showcase.transfer.stop")}
            </Button>
          </div>
        ) : (
          <Button variant={shown.length ? "outline" : "default"} onClick={() => void start()}>
            <ScanFace aria-hidden />
            {shown.length ? t("showcase.people.findAgain") : t("showcase.people.find")}
          </Button>
        )}
      </div>
      {dl?.phase === "failed" && !installed && (
        <p role="alert" className="mt-2 text-sm text-destructive">
          {t(`setup.download.errors.${dl.errorCode ?? "generic"}`, { defaultValue: t("errors.generic") })}
        </p>
      )}

      {installed && shown.length > 0 && (
        <ul aria-label={t("showcase.people.listLabel")} className="-mx-1 mt-4 flex gap-1 overflow-x-auto overscroll-x-contain px-1 pb-1">
          {shown.map((p) => {
            const label = name(p, indexOf.get(p.id) ?? 0);
            const active = person === p.id;
            return (
              <li key={p.id} className="relative w-20 shrink-0">
                <button
                  type="button"
                  aria-pressed={active}
                  onClick={() => setPerson(active ? null : p.id)}
                  className={cn(
                    "flex w-full flex-col items-center gap-1.5 rounded-xl p-1.5 outline-none transition-colors hover:bg-muted focus-visible:ring-[3px] focus-visible:ring-ring/60",
                    active && "bg-brand-tint",
                  )}
                >
                  <Avatar faceId={p.coverFaceId} className={cn("ring-2 ring-transparent ring-offset-2 ring-offset-card", active && "ring-brand")} />
                  <span className={cn("w-full truncate text-center text-xs", p.name ? "font-medium" : "text-muted-foreground")}>
                    <bdi>{label}</bdi>
                  </span>
                  <span className="text-[0.7rem] text-muted-foreground tabular-nums">{t("showcase.people.photos", { count: p.paths.length, n: n(p.paths.length) })}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}

      {person !== null && (() => {
        const p = shown.find((x) => x.id === person) ?? (people.data ?? []).find((x) => x.id === person);
        if (!p) return null;
        return (
          <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-brand-tint/60 px-3 py-2 text-sm">
            <span className="min-w-0 flex-1">
              {t("showcase.people.showing")} <bdi className="font-semibold">{name(p, indexOf.get(p.id) ?? 0)}</bdi>
            </span>
            <Button variant="ghost" size="sm" onClick={() => setEditing(p)}>
              <Pencil aria-hidden />
              {t("showcase.people.edit")}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setPerson(null)}>
              <X aria-hidden />
              {t("showcase.people.showAll")}
            </Button>
          </div>
        );
      })()}

      <EditPersonDialog
        person={editing}
        others={(people.data ?? []).filter((x) => x.id !== editing?.id)}
        nameOf={(p) => name(p, indexOf.get(p.id) ?? 0)}
        onClose={() => setEditing(null)}
        onMerged={(into) => setPerson(into)}
      />
    </section>
  );
}

function EditPersonDialog({
  person,
  ...rest
}: {
  person: PersonView | null;
  others: PersonView[];
  nameOf: (p: PersonView) => string;
  onClose: () => void;
  onMerged: (into: number) => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={person !== null} onOpenChange={(o) => !o && rest.onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("showcase.people.editTitle")}</DialogTitle>
          <DialogDescription>{t("showcase.people.editBody")}</DialogDescription>
        </DialogHeader>
        {person && <EditPersonForm key={person.id} person={person} {...rest} />}
      </DialogContent>
    </Dialog>
  );
}

function EditPersonForm({
  person,
  others,
  nameOf,
  onClose,
  onMerged,
}: {
  person: PersonView;
  others: PersonView[];
  nameOf: (p: PersonView) => string;
  onClose: () => void;
  onMerged: (into: number) => void;
}) {
  const { t } = useTranslation();
  const qc = useQueryClient();
  const fail = useFail();
  const nameId = useId();
  const mergeId = useId();
  const [value, setValue] = useState(person.name ?? "");
  const [mergeWith, setMergeWith] = useState<string>("none");
  const [saving, setSaving] = useState(false);

  const save = async () => {
    setSaving(true);
    try {
      await facesApi.rename(person.id, value.trim() || null);
      if (mergeWith !== "none") {
        const into = Number(mergeWith);
        await facesApi.merge(into, person.id);
        // Keep the name typed here if the other person had none.
        const other = others.find((o) => o.id === into);
        if (value.trim() && !other?.name) await facesApi.rename(into, value.trim());
        onMerged(into);
      }
      await qc.invalidateQueries({ queryKey: ["faces", "people"] });
      onClose();
    } catch (e) {
      fail(e);
    } finally {
      setSaving(false);
    }
  };

  return (
    <form
      className="grid gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <div className="flex items-center gap-3">
        <Avatar faceId={person.coverFaceId} />
        <div className="grid min-w-0 flex-1 gap-1.5">
          <label htmlFor={nameId} className="text-sm font-medium">
            {t("showcase.people.name")}
          </label>
          <input
            id={nameId}
            name="person-name"
            value={value}
            onChange={(e) => setValue(e.target.value)}
            placeholder={t("showcase.people.namePlaceholder")}
            autoComplete="off"
            maxLength={80}
            className="h-9 w-full rounded-lg border border-input bg-transparent px-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
          />
        </div>
      </div>
      {others.length > 0 && (
        <div className="grid gap-1.5">
          <label htmlFor={mergeId} className="text-sm font-medium">
            {t("showcase.people.merge")}
          </label>
          <Select value={mergeWith} onValueChange={setMergeWith}>
            <SelectTrigger id={mergeId} className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="none">{t("showcase.people.mergeNone")}</SelectItem>
              {others.map((o) => (
                <SelectItem key={o.id} value={String(o.id)}>
                  <bdi>{nameOf(o)}</bdi>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <p className="text-xs text-muted-foreground">{t("showcase.people.mergeHint")}</p>
        </div>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" disabled={saving}>
          {saving && <LoaderCircle className="animate-spin motion-reduce:animate-none" aria-hidden />}
          {t("common.save")}
        </Button>
      </DialogFooter>
    </form>
  );
}
