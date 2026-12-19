/**
 * Browser-only stand-ins for backend commands, so the UI can be designed and
 * screenshotted with plain `vite`. Never loaded inside Tauri.
 */
import catalogJson from "../../src-tauri/resources/models.json";
import categoriesJson from "../../src-tauri/resources/categories.default.json";
import type {
  CategoriesState,
  Listing,
  Collection,
  CollectionSource,
  BatchQuery,
  BatchSummary,
  MoveRequest,
  MoveRow,
  MoveSnapshot,
  PlanSummary,
  UndoPreview,
  UndoTarget,
  AnalysisEvent,
  AnalysisSnapshot,
  AnalyzedFile,
  CatalogView,
  Category,
  DownloadProgress,
  FileKind,
  HardwareInfo,
  JobState,
  ModelView,
} from "./api";

const GB = 1024 ** 3;

export function mockHardware(): HardwareInfo {
  return {
    os: "macos",
    arch: "aarch64",
    cpuBrand: "Apple M3 Pro",
    cpuCores: 12,
    totalRamBytes: 18 * GB,
    availableRamBytes: 9 * GB,
    appleSilicon: true,
    gpus: [{ name: "Apple Silicon GPU", vramBytes: null, backend: "metal" }],
    freeDiskBytes: 183 * GB,
  };
}

export function mockCatalog(): CatalogView {
  const models = (catalogJson.models as unknown as Omit<ModelView, "totalSize" | "install" | "fitsRam" | "fitsDisk" | "linked">[]).map(
    (m) => ({
      ...m,
      totalSize: m.files.reduce((a, f) => a + f.size, 0),
      install: { state: "notInstalled" } as const,
      fitsRam: m.ramMinGB <= 18,
      fitsDisk: true,
      linked: null,
    }),
  );
  return { models, recommendedId: "qwen3-vl-4b-q4km" };
}

type Listener = (p: DownloadProgress) => void;
const listeners = new Set<Listener>();
const timers = new Map<string, ReturnType<typeof setInterval>>();
const received = new Map<string, number>();

export function mockSubscribe(cb: Listener) {
  listeners.add(cb);
  return () => listeners.delete(cb);
}

const emit = (p: DownloadProgress) => listeners.forEach((l) => l(p));

export function mockStartDownload(id: string) {
  const total = mockCatalog().models.find((m) => m.id === id)!.totalSize;
  const rate = 42 * 1024 * 1024;
  const fail = new URLSearchParams(location.search).get("dlfail") === "1";
  timers.set(
    id,
    setInterval(() => {
      const r = Math.min(total, (received.get(id) ?? 0) + rate / 4);
      received.set(id, r);
      const base = { modelId: id, totalBytes: total, receivedBytes: r, errorCode: null, errorMessage: null };
      if (fail && r > total * 0.3) {
        clearInterval(timers.get(id));
        emit({ ...base, phase: "failed", bytesPerSec: 0, errorCode: "network", errorMessage: "mock" });
      } else if (r >= total) {
        clearInterval(timers.get(id));
        emit({ ...base, phase: "verifying", bytesPerSec: 0 });
        setTimeout(() => emit({ ...base, phase: "completed", bytesPerSec: 0 }), 1200);
      } else emit({ ...base, phase: "downloading", bytesPerSec: rate });
    }, 250),
  );
}

export function mockPause(id: string) {
  clearInterval(timers.get(id));
  const total = mockCatalog().models.find((m) => m.id === id)!.totalSize;
  emit({ modelId: id, phase: "paused", receivedBytes: received.get(id) ?? 0, totalBytes: total, bytesPerSec: 0, errorCode: null, errorMessage: null });
}

export function mockCancel(id: string) {
  clearInterval(timers.get(id));
  received.delete(id);
  emit({ modelId: id, phase: "cancelled", receivedBytes: 0, totalBytes: 0, bytesPerSec: 0, errorCode: null, errorMessage: null });
}

// ---------------------------------------------------------------- analysis (browser preview only)

export const mockCategories = () => categoriesJson.categories as unknown as Category[];

/** Browser preview: the shipped categories, read-only (editing needs the app). */
export async function mockCategoriesCall(cmd: string): Promise<CategoriesState> {
  if (cmd !== "categories_state") throw { code: "notAvailable", message: "editing categories needs the Bowerly app" };
  return {
    presets: [{ id: 1, name: "", builtin: true, active: true, count: categoriesJson.categories.length }],
    categories: mockCategories().map((c) => ({
      ...c,
      kinds: c.kinds ?? [],
      description: c.description ?? "",
      folderName: null,
      builtin: true,
      system: c.id === "sensitive" || c.id === "screenshots",
    })),
    names: {},
  };
}

const analysisListeners = new Set<(e: AnalysisEvent) => void>();
let analysisTimer: ReturnType<typeof setInterval> | undefined;
let analysisState: JobState = "completed";
let analysisRun = 0;

export function mockAnalysisSubscribe(cb: (e: AnalysisEvent) => void) {
  analysisListeners.add(cb);
  return () => void analysisListeners.delete(cb);
}

const SAMPLE: [string, FileKind, string, number | null][] = [
  ["IMG_4821.HEIC", "image", "photos", 0.97],
  ["Screenshot 2026-12-01 at 10.22.31.png", "image", "screenshots_useful", 0.93],
  ["Screenshot 2026-11-29 at 18.02.11.png", "image", "screenshots_junk", 0.81],
  ["invoice-dec.pdf", "pdf", "invoices_receipts", 0.99],
  ["Office lease.docx", "document", "contracts", 0.96],
  ["bank-statement-nov.pdf", "pdf", "bank_tax", 0.88],
  ["notes-week7.md", "document", "study_work", 0.94],
  ["scan_0001.pdf", "pdf", "needs_review", null],
  ["سنڌي شاعري.docx", "document", "study_work", 0.71],
  ["beach-trip.JPG", "image", "photos", 0.98],
  ["IMG_0042.PNG", "image", "photos", 0.42],
  ["holiday.mp4", "video", "videos", null],
  ["podcast.mp3", "audio", "audio", null],
  ["backup.zip", "archive", "archives", null],
  ["Setup.dmg", "installer", "installers", null],
];

function mockItem(i: number): AnalyzedFile {
  const [name, kind, cat, conf] = SAMPLE[i % SAMPLE.length]!;
  const ai = kind === "image" || kind === "pdf" || kind === "document";
  const low = conf !== null && conf < 0.55;
  const noText = cat === "needs_review";
  return {
    id: i,
    path: `/Users/me/Downloads/${name}`,
    relPath: i < SAMPLE.length ? name : `more/${i}-${name}`,
    name,
    ext: name.split(".").pop()!.toLowerCase(),
    kind,
    size: 40_000 + i * 91_337,
    hash: String(i),
    method: kind === "image" ? "vision" : ai ? "text" : "rule",
    aiCategory: ai && !noText ? cat : null,
    confidence: conf,
    category: low ? "needs_review" : cat,
    reviewReason: low ? "lowConfidence" : noText ? "noText" : null,
    cached: i % 7 === 3,
    likelyScreenshot: name.startsWith("Screenshot"),
    elapsedMs: 700,
  };
}

export function mockStartAnalysis(folder: string, includeSubfolders: boolean, useAi = true): AnalysisSnapshot {
  clearInterval(analysisTimer);
  const run = ++analysisRun; // a newer run supersedes this one
  const total = Number(new URLSearchParams(location.search).get("files") ?? 30);
  const jobId = "mock";
  const emit = (e: AnalysisEvent) => analysisListeners.forEach((l) => l(e));
  let i = 0;
  analysisState = "scanning";
  setTimeout(() => {
    if (run !== analysisRun) return;
    emit({ type: "scanned", jobId, total, skipped: [{ relPath: "Thing.app", reason: "package", isDir: true }], skippedCounts: { hidden: 3, package: 1 } });
    analysisState = "running";
    emit({ type: "state", jobId, state: "running", error: null });
    analysisTimer = setInterval(() => {
      if (analysisState === "paused") return;
      if (analysisState === "cancelled" || i >= total) {
        clearInterval(analysisTimer);
        if (analysisState !== "cancelled") emit({ type: "state", jobId, state: "completed", error: null });
        return;
      }
      const item = mockItem(i);
      emit({ type: "current", jobId, file: { id: i, name: item.name, relPath: item.relPath, kind: item.kind, thumb: null } });
      emit({ type: "item", jobId, item });
      i++;
    }, 350);
  }, 600);
  return {
    jobId, folder, includeSubfolders, state: "scanning", error: null, total: 0, items: [], skipped: [],
    skippedCounts: {}, current: null, modelId: useAi ? "qwen3-vl-2b-q4km" : "none", useAi,
  };
}

export function mockAnalysisControl(action: "pause" | "resume" | "cancel") {
  const emit = (e: AnalysisEvent) => analysisListeners.forEach((l) => l(e));
  analysisState = action === "pause" ? "paused" : action === "resume" ? "running" : "cancelled";
  emit({ type: "state", jobId: "mock", state: analysisState, error: null });
}

/** Browser preview: ?demo=live starts a fake run, ?demo=review shows a finished plan. */
export function mockDemoSnapshot(): AnalysisSnapshot | null {
  const demo = new URLSearchParams(location.search).get("demo");
  const folder = "/Users/me/Downloads";
  if (demo === "live") return mockStartAnalysis(folder, false);
  if (demo !== "review") return null;
  const items = SAMPLE.map((_, i) => mockItem(i));
  return {
    jobId: "mock", folder, includeSubfolders: true, state: "completed", error: null, total: items.length, items,
    skipped: [
      { relPath: "Thing.app", reason: "package", isDir: true },
      { relPath: "movie.mp4.crdownload", reason: "inUse", isDir: false },
    ],
    skippedCounts: { hidden: 4, package: 1, inUse: 1 }, current: null, modelId: "qwen3-vl-2b-q4km", useAi: true,
  };
}

// ---------------------------------------------------------------- moving & history (browser preview only)

export function mockPlan(req: MoveRequest): PlanSummary {
  const conflicts: PlanSummary["conflicts"] = [
    { id: 0, name: "IMG_4821.HEIC", category: "photos", destFolder: "Photos", identical: true, resolution: null,
      with: { type: "disk", path: "/Users/me/Downloads/Photos/IMG_4821.HEIC", name: "IMG_4821.HEIC", isDir: false } },
    { id: 3, name: "invoice-dec.pdf", category: "invoices_receipts", destFolder: "Invoices & Receipts", identical: false, resolution: null,
      with: { type: "disk", path: "/Users/me/Downloads/Invoices & Receipts/invoice-dec.pdf", name: "Invoice-Dec.pdf", isDir: false } },
    { id: 8, name: "سنڌي شاعري.docx", category: "study_work", destFolder: "Study & Work", identical: null, resolution: null,
      with: { type: "batch", otherId: 6 } },
  ].map((c) => ({ ...c, resolution: req.resolutions[c.id] ?? req.defaultResolution }) as PlanSummary["conflicts"][number]);
  const unresolved = conflicts.filter((c) => !c.resolution).length;
  return { moves: 15 - unresolved, unchanged: 0, kept: 0, blocked: 0, newFolders: 9, conflicts, unresolved };
}

const moveListeners = new Set<(s: MoveSnapshot) => void>();
let moveTimer: ReturnType<typeof setInterval> | undefined;
let moveCancelled = false;

export function mockMovesSubscribe(cb: (s: MoveSnapshot) => void) {
  moveListeners.add(cb);
  return () => void moveListeners.delete(cb);
}

export function mockStartMoves(req: MoveRequest): MoveSnapshot {
  const total = 15;
  moveCancelled = false;
  const snap: MoveSnapshot = {
    jobId: "mock-batch", analysisJobId: req.jobId, folder: "/Users/me/Downloads", state: "running", error: null,
    progress: { done: 0, total, moved: 0, failed: 0, current: null }, failures: [], unchanged: 0, kept: 0, blocked: 0,
    foldersCreated: 0, byCategory: {}, inHistory: false,
  };
  clearInterval(moveTimer);
  moveTimer = setInterval(() => {
    const p = snap.progress;
    if (moveCancelled || p.done >= total) {
      clearInterval(moveTimer);
      Object.assign(snap, {
        state: moveCancelled ? "cancelled" : "completed",
        failures: [{ id: 9, name: "beach-trip.JPG", code: "changed" }],
        foldersCreated: 8, inHistory: true,
        byCategory: { photos: 2, screenshots_useful: 1, screenshots_junk: 1, invoices_receipts: 1, contracts: 1, bank_tax: 1, study_work: 2, needs_review: 2, videos: 1, audio: 1, archives: 1 },
      });
      snap.progress = { ...p, moved: p.done - 1, failed: 1, current: null };
    } else {
      snap.progress = { ...p, done: p.done + 1, moved: p.done + 1, current: SAMPLE[p.done % SAMPLE.length]![0] };
    }
    moveListeners.forEach((l) => l({ ...snap }));
  }, 180);
  return snap;
}

export function mockCancelMoves() {
  moveCancelled = true;
}

const DAY = 86_400_000;
export function mockBatches(q: BatchQuery): BatchSummary[] {
  if (new URLSearchParams(location.search).get("history") === "empty") return [];
  const all: BatchSummary[] = [
    { id: "mock-batch", startedAt: new Date(Date.now() - 3 * 60_000).toISOString(), finishedAt: new Date().toISOString(),
      sourceFolder: "/Users/me/Downloads", fileCount: 14, modelUsed: "qwen3-vl-2b-q4km", status: "completed", moved: 14, undone: 0, missing: 0,
      totalSize: 48_000_000, categories: [{ category: "photos", count: 4 }, { category: "invoices_receipts", count: 3 }, { category: "study_work", count: 3 }, { category: "needs_review", count: 2 }, { category: "videos", count: 2 }] },
    { id: "mock-b2", startedAt: new Date(Date.now() - 2 * DAY).toISOString(), finishedAt: new Date(Date.now() - 2 * DAY).toISOString(),
      sourceFolder: "/Users/me/Desktop/سنڌي ڪتاب", fileCount: 220, modelUsed: null, status: "partially_undone", moved: 180, undone: 38, missing: 2,
      totalSize: 1_200_000_000, categories: [{ category: "pdfs", count: 120 }, { category: "images", count: 80 }, { category: "screenshots", count: 20 }] },
    { id: "mock-b3", startedAt: new Date(Date.now() - 9 * DAY).toISOString(), finishedAt: null,
      sourceFolder: "/Users/me/Pictures/Phone", fileCount: 3120, modelUsed: "qwen3-vl-4b-q4km", status: "interrupted", moved: 3120, undone: 0, missing: 0,
      totalSize: 9_400_000_000, categories: [{ category: "photos", count: 2900 }, { category: "screenshots_junk", count: 220 }] },
  ];
  const s = q.search?.toLowerCase();
  return all.filter((b) => (!q.status || b.status === q.status) && (!q.category || b.categories.some((c) => c.category === q.category)) && (!s || b.id === "mock-batch"));
}

export function mockMoveRows(batchId: string, search?: string): MoveRow[] {
  const rows = SAMPLE.slice(0, 14).map(([name, kind, cat, conf], i): MoveRow => ({
    id: i + 1, batchId, fileName: i === 3 ? "invoice-dec-01.pdf" : name, originalFileName: name,
    movedFrom: `/Users/me/Downloads/${name}`, movedTo: `/Users/me/Downloads/${cat}/${name}`, fileExt: name.split(".").pop()!.toLowerCase(),
    fileKind: kind, fileSize: 40_000 + i * 91_337, fileHash: String(i), category: cat, aiConfidence: conf,
    duplicateAction: i === 3 ? "renamed" : i === 0 ? "duplicates-folder" : "none", movedAt: new Date().toISOString(),
    status: i === 5 ? "undone" : i === 6 ? "missing" : "moved", restoredTo: null, undoneAt: null,
  }));
  const s = search?.toLowerCase();
  return s ? rows.filter((r) => r.fileName.toLowerCase().includes(s)) : rows;
}

export function mockUndoPreview(target: UndoTarget): UndoPreview {
  if (target.type === "file") return { total: 1, issues: [] };
  return {
    total: 12,
    issues: [
      { moveId: 2, fileName: "Screenshot 2026-12-01 at 10.22.31.png", movedFrom: "/Users/me/Downloads/Screenshot 2026-12-01 at 10.22.31.png", movedTo: "/Users/me/Downloads/Useful Screenshots/Screenshot 2026-12-01 at 10.22.31.png", kinds: ["changed"] },
      { moveId: 4, fileName: "Office lease.docx", movedFrom: "/Users/me/Downloads/Office lease.docx", movedTo: "/Users/me/Downloads/Contracts/Office lease.docx", kinds: ["occupied"] },
      { moveId: 7, fileName: "notes-week7.md", movedFrom: "/Users/me/Downloads/notes-week7.md", movedTo: "/Users/me/Downloads/Study & Work/notes-week7.md", kinds: ["missing"] },
    ],
  };
}

/** A believable photo folder for designing the Showcase. */
export function mockListing(folder: string): Listing {
  const kinds: [FileKind, string][] = [["image", "jpg"], ["image", "heic"], ["video", "mov"], ["pdf", "pdf"], ["image", "png"]];
  const files = Array.from({ length: 240 }, (_, i) => {
    const [kind, ext] = kinds[i % 7 === 0 ? 2 + (i % 3) : i % 2]!;
    const name = `IMG_${String(4000 + i).padStart(4, "0")}.${ext}`;
    const rel = i % 5 === 0 ? `Wedding/${name}` : name;
    return { pathText: `${folder}/${rel}`, relPath: rel, name, ext, kind, size: 800_000 + ((i * 7919) % 6_000_000), modifiedMs: Date.now() - i * 3_600_000 };
  });
  return { root: folder, files, truncated: false };
}

export function mockCollection(source: CollectionSource): Collection {
  const base = mockListing("/Users/demo/Documents").files.slice(0, source === "sorted" ? 120 : 14);
  const cats = ["Images", "Documents", "Videos"];
  const files = base.map((f, i) => ({
    ...f,
    relPath: f.pathText,
    missing: i % 17 === 5,
    category: source === "sorted" ? cats[i % 3]! : null,
    batchId: source === "sorted" ? `batch-${i % 2}` : null,
    at: Date.now() - i * 86_400_000,
  }));
  return { files, truncated: false };
}
