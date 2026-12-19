/**
 * Typed bridge to the Rust backend. Every command used by the UI is declared
 * here so the call sites stay type-safe. Outside Tauri (plain `vite`, tests)
 * a small in-memory/localStorage fallback keeps the UI usable for design work.
 */
import { invoke } from "@tauri-apps/api/core";

export type ThemePref = "system" | "light" | "dark";
export type DuplicateDefault = "ask" | "duplicatesFolder" | "rename";

export interface Settings {
  language: string | null;
  theme: ThemePref;
  setupComplete: boolean;
  duplicateDefault: DuplicateDefault;
  includeSubfolders: boolean;
  concurrency: number;
  confidenceThreshold: number;
  activeModelId: string | null;
  /** Language of created category folders; null = same as the app. */
  folderLanguage: string | null;
  privacyMode: PrivacyMode;
  /** Type categories (images, pdfs, …) whose files are sorted without reading their contents. */
  neverReadCategories: string[];
  /** Absolute paths, or name patterns with * and ?, that sorts never touch. */
  excluded: string[];
  /** Write file names and paths into the log files (troubleshooting). */
  logFilePaths: boolean;
}

/** Mirrors `settings::PRIVACY_MODES`. */
export type PrivacyMode = "content" | "metadataOnly" | "skipSensitive";
export const PRIVACY_MODES: PrivacyMode[] = ["content", "metadataOnly", "skipSensitive"];
/** Mirrors `settings::READABLE_TYPE_CATEGORIES`. */
export const READABLE_TYPE_CATEGORIES = ["images", "pdfs", "documents", "spreadsheets", "presentations"] as const;

export interface AppInfo {
  version: string;
  platform: string;
  arch: string;
}

export type PathKind = "directory" | "file" | "missing";

/** Shape of errors serialized by `AppError` in Rust. */
export interface ApiError {
  code: string;
  message: string;
}

export const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const DEFAULT_SETTINGS: Settings = {
  language: null,
  theme: "system",
  setupComplete: false,
  duplicateDefault: "ask",
  includeSubfolders: false,
  concurrency: 2,
  confidenceThreshold: 0.55,
  activeModelId: null,
  folderLanguage: null,
  privacyMode: "content",
  neverReadCategories: [],
  excluded: [],
  logFilePaths: false,
};

const LS_KEY = "bowerly.settings.dev";

export const api = {
  async getSettings(): Promise<Settings> {
    if (isTauri()) return invoke<Settings>("get_settings");
    const raw = localStorage.getItem(LS_KEY);
    // Browser-only design preview aids: ?lang=sd&theme=dark&setup=done (never used inside Tauri).
    const q = new URLSearchParams(location.search);
    const preview: Partial<Settings> = {};
    if (q.get("lang")) preview.language = q.get("lang");
    if (q.get("theme")) preview.theme = q.get("theme") as ThemePref;
    if (q.get("setup") === "done") preview.setupComplete = true;
    return { ...DEFAULT_SETTINGS, ...(raw ? (JSON.parse(raw) as Partial<Settings>) : {}), ...preview };
  },
  async setSettings(settings: Settings): Promise<Settings> {
    if (isTauri()) return invoke<Settings>("set_settings", { settings });
    localStorage.setItem(LS_KEY, JSON.stringify(settings));
    return settings;
  },
  async pathKind(path: string): Promise<PathKind> {
    if (isTauri()) return invoke<PathKind>("path_kind", { path });
    return "directory";
  },
  async appInfo(): Promise<AppInfo> {
    if (isTauri()) return invoke<AppInfo>("app_info");
    return { version: "0.1.0-dev", platform: "web", arch: "unknown" };
  },
  /** Labels for the native menus (macOS app menu, tray), in the UI language. */
  async setShellLabels(labels: ShellLabels): Promise<void> {
    if (isTauri()) await invoke("set_shell_labels", { labels });
  },
  /** A native menu item (About, Settings…) asked for a page. */
  async onShellNavigate(cb: (path: string) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<string>("shell://navigate", (e) => cb(e.payload));
  },
};

/** Keys of the `shell` section in src/locales/*.json (mirrors `ShellLabels` in shell.rs). */
export const SHELL_LABEL_KEYS = [
  "about", "settings", "services", "hide", "hideOthers", "showAll", "quit",
  "editMenu", "undo", "redo", "cut", "copy", "paste", "selectAll",
  "windowMenu", "minimize", "zoom", "closeWindow", "show",
] as const;
export type ShellLabels = Record<(typeof SHELL_LABEL_KEYS)[number], string>;

// ---------------------------------------------------------------- setup wizard

export interface GpuInfo {
  name: string;
  vramBytes: number | null;
  backend: "metal" | "vulkan" | "cpu";
}

export interface HardwareInfo {
  os: string;
  arch: string;
  cpuBrand: string;
  cpuCores: number;
  totalRamBytes: number;
  availableRamBytes: number;
  appleSilicon: boolean;
  gpus: GpuInfo[];
  freeDiskBytes: number;
}

export interface ModelFile {
  role: "model" | "mmproj";
  fileName: string;
  url: string;
  sha256: string;
  size: number;
}

export type InstallState =
  | { state: "notInstalled" }
  | { state: "partial"; downloadedBytes: number }
  | { state: "installed" };

export interface ModelView {
  id: string;
  name: string;
  family: string;
  params: string;
  quant: string;
  tier: "lite" | "balanced" | "accurate";
  speed: number;
  accuracy: number;
  ramMinGB: number;
  ramRecommendedGB: number;
  homepage: string;
  license: { id: string; name: string; url: string };
  files: ModelFile[];
  totalSize: number;
  install: InstallState;
  fitsRam: boolean;
  fitsDisk: boolean;
  /** Used from files elsewhere on the computer instead of Bowerly's own copy. */
  linked: { path: string; missing: boolean } | null;
}

/** Result of checking files picked under "Use a model already on this computer". */
export type LinkOutcome =
  | { result: "linked"; modelId: string }
  | { result: "alreadyInstalled"; modelId: string }
  | { result: "needsPart"; modelId: string; role: string; fileName: string }
  | { result: "mismatch"; modelId: string }
  | { result: "notRecognized" };

export interface LinkProgress {
  doneBytes: number;
  totalBytes: number;
}

export interface CatalogView {
  models: ModelView[];
  recommendedId: string | null;
}

export type DownloadPhase = "downloading" | "verifying" | "paused" | "cancelled" | "completed" | "failed";

export interface DownloadProgress {
  modelId: string;
  phase: DownloadPhase;
  receivedBytes: number;
  totalBytes: number;
  bytesPerSec: number;
  errorCode: string | null;
  errorMessage: string | null;
}

export interface SelfTestResult {
  ok: boolean;
  checks: {
    id: string;
    ok: boolean;
    detail: string | null;
    category: string | null;
    elapsedMs: number | null;
    gpu: boolean | null;
  }[];
}

export const setupApi = {
  async hardware(): Promise<HardwareInfo> {
    if (isTauri()) return invoke<HardwareInfo>("get_hardware");
    return (await import("./mock")).mockHardware();
  },
  async catalog(): Promise<CatalogView> {
    if (isTauri()) return invoke<CatalogView>("get_model_catalog");
    return (await import("./mock")).mockCatalog();
  },
  async startDownload(modelId: string): Promise<void> {
    if (isTauri()) return invoke("start_model_download", { modelId });
    (await import("./mock")).mockStartDownload(modelId);
  },
  async pauseDownload(modelId: string): Promise<void> {
    if (isTauri()) return invoke("pause_model_download", { modelId });
    (await import("./mock")).mockPause(modelId);
  },
  async cancelDownload(modelId: string): Promise<void> {
    if (isTauri()) return invoke("cancel_model_download", { modelId });
    (await import("./mock")).mockCancel(modelId);
  },
  async deleteModel(modelId: string): Promise<void> {
    if (isTauri()) return invoke("delete_model", { modelId });
  },
  /** Checks picked files and, when they make up a whole model, uses them in place. */
  async linkModelFiles(files: string[]): Promise<LinkOutcome> {
    if (isTauri()) return invoke<LinkOutcome>("link_model_files", { files });
    await new Promise((r) => setTimeout(r, 900));
    return { result: "notRecognized" };
  },
  async onLinkProgress(cb: (p: LinkProgress) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<LinkProgress>("model-link", (e) => cb(e.payload));
  },
  async selfTest(modelId: string): Promise<SelfTestResult> {
    if (isTauri()) return invoke<SelfTestResult>("model_self_test", { modelId });
    await new Promise((r) => setTimeout(r, 900));
    const base = { detail: null, category: null, elapsedMs: null, gpu: null };
    return {
      ok: true,
      checks: [
        { id: "files", ok: true, ...base },
        { id: "format", ok: true, ...base },
        { id: "inference", ok: true, ...base, category: "screenshot_useful", elapsedMs: 1240, gpu: true },
      ],
    };
  },
  /** Subscribes to download progress events. Returns an unsubscribe function. */
  async onDownloadProgress(cb: (p: DownloadProgress) => void): Promise<() => void> {
    if (isTauri()) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<DownloadProgress>("model-download", (e) => cb(e.payload));
    }
    return (await import("./mock")).mockSubscribe(cb);
  },
};

// ---------------------------------------------------------------- sort: analysis (dry run)

export type FileKind =
  | "image" | "pdf" | "document" | "spreadsheet" | "presentation" | "video"
  | "audio" | "archive" | "code" | "font" | "installer" | "other";
export type Method = "vision" | "text" | "rule";
export type ReviewReason = "lowConfidence" | "noText" | "encrypted" | "unsupported" | "tooLarge" | "unreadable" | "failed" | "sensitive";
export type SkipReason = "hidden" | "system" | "symlink" | "package" | "inUse" | "permission" | "sortedFolder" | "excluded" | "sensitive";
export type JobState = "scanning" | "loading" | "running" | "paused" | "completed" | "cancelled" | "failed";

export const NEEDS_REVIEW = "needs_review";
/** Review-table choice: don't move this file. Mirrors `planner::KEEP_IN_PLACE`. */
export const KEEP_IN_PLACE = "keep_in_place";

export interface Category {
  id: string;
  method: Method;
  description: string;
  kinds: FileKind[];
}

export interface AnalyzedFile {
  id: number;
  path: string;
  relPath: string;
  name: string;
  ext: string | null;
  kind: FileKind;
  size: number;
  hash: string;
  method: Method;
  aiCategory: string | null;
  confidence: number | null;
  category: string;
  reviewReason: ReviewReason | null;
  cached: boolean;
  likelyScreenshot: boolean;
  elapsedMs: number;
}

export interface CurrentFile {
  id: number;
  name: string;
  relPath: string;
  kind: FileKind;
  thumb: string | null;
}

export interface Skipped {
  relPath: string;
  reason: SkipReason;
  isDir: boolean;
}

export interface JobError {
  code: string;
  message: string;
}

export interface AnalysisSnapshot {
  jobId: string;
  folder: string;
  includeSubfolders: boolean;
  state: JobState;
  error: JobError | null;
  total: number;
  items: AnalyzedFile[];
  skipped: Skipped[];
  skippedCounts: Partial<Record<SkipReason, number>>;
  current: CurrentFile | null;
  modelId: string | null;
  /** False = sorted by file type only, without the AI model. */
  useAi: boolean;
}

export type AnalysisEvent =
  | { type: "state"; jobId: string; state: JobState; error: JobError | null }
  | { type: "scanned"; jobId: string; total: number; skipped: Skipped[]; skippedCounts: Partial<Record<SkipReason, number>> }
  | { type: "current"; jobId: string; file: CurrentFile }
  | { type: "item"; jobId: string; item: AnalyzedFile }
  | { type: "skip"; jobId: string; skipped: Skipped };

export const sortApi = {
  async categories(): Promise<Category[]> {
    if (isTauri()) return (await invoke<{ categories: Category[] }>("get_categories")).categories;
    return (await import("./mock")).mockCategories();
  },
  async start(folder: string, includeSubfolders: boolean, sortedFolderNames: string[], useAi: boolean): Promise<AnalysisSnapshot> {
    if (isTauri()) return invoke<AnalysisSnapshot>("start_analysis", { folder, includeSubfolders, sortedFolderNames, useAi });
    return (await import("./mock")).mockStartAnalysis(folder, includeSubfolders, useAi);
  },
  async get(): Promise<AnalysisSnapshot | null> {
    if (isTauri()) return invoke<AnalysisSnapshot | null>("get_analysis");
    return (await import("./mock")).mockDemoSnapshot(); // ?demo=live|review
  },
  async pause(jobId: string): Promise<void> {
    if (isTauri()) return invoke("pause_analysis", { jobId });
    (await import("./mock")).mockAnalysisControl("pause");
  },
  async resume(jobId: string): Promise<void> {
    if (isTauri()) return invoke("resume_analysis", { jobId });
    (await import("./mock")).mockAnalysisControl("resume");
  },
  async cancel(jobId: string): Promise<void> {
    if (isTauri()) return invoke("cancel_analysis", { jobId });
    (await import("./mock")).mockAnalysisControl("cancel");
  },
  async clear(): Promise<void> {
    if (isTauri()) return invoke("clear_analysis");
    (await import("./mock")).mockAnalysisControl("cancel");
  },
  /** Subscribes to analysis events. Returns an unsubscribe function. */
  async onEvent(cb: (e: AnalysisEvent) => void): Promise<() => void> {
    if (isTauri()) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<AnalysisEvent>("analysis", (e) => cb(e.payload));
    }
    return (await import("./mock")).mockAnalysisSubscribe(cb);
  },
};

// ---------------------------------------------------------------- sort: moving

export type Resolution = "duplicatesFolder" | "rename" | "skip";

export interface MoveRequest {
  jobId: string;
  /** file id → category id (or KEEP_IN_PLACE) */
  overrides: Record<number, string>;
  /** category id → localized folder name (sanitized by the backend) */
  folderNames: Record<string, string>;
  resolutions: Record<number, Resolution>;
  defaultResolution: Resolution | null;
}

export type ConflictWith =
  | { type: "disk"; path: string; name: string; isDir: boolean }
  | { type: "batch"; otherId: number };

export interface Conflict {
  id: number;
  name: string;
  category: string;
  destFolder: string;
  with: ConflictWith;
  identical: boolean | null;
  resolution: Resolution | null;
}

export interface PlanSummary {
  moves: number;
  unchanged: number;
  kept: number;
  blocked: number;
  newFolders: number;
  conflicts: Conflict[];
  unresolved: number;
}

export type MoveState = "running" | "completed" | "cancelled" | "failed";
export type MoveFailureCode = "missing" | "changed" | "destinationExists" | "permission" | "io";

export interface MoveSnapshot {
  jobId: string;
  analysisJobId: string;
  folder: string;
  state: MoveState;
  error: JobError | null;
  progress: { done: number; total: number; moved: number; failed: number; current: string | null };
  failures: { id: number; name: string; code: MoveFailureCode }[];
  unchanged: number;
  kept: number;
  blocked: number;
  foldersCreated: number;
  byCategory: Record<string, number>;
  inHistory: boolean;
}

export const moveApi = {
  async plan(request: MoveRequest): Promise<PlanSummary> {
    if (isTauri()) return invoke<PlanSummary>("plan_moves", { request });
    return (await import("./mock")).mockPlan(request);
  },
  async start(request: MoveRequest): Promise<MoveSnapshot> {
    if (isTauri()) return invoke<MoveSnapshot>("start_moves", { request });
    return (await import("./mock")).mockStartMoves(request);
  },
  async get(): Promise<MoveSnapshot | null> {
    if (isTauri()) return invoke<MoveSnapshot | null>("get_move_job");
    return null;
  },
  async cancel(jobId: string): Promise<void> {
    if (isTauri()) return invoke("cancel_moves", { jobId });
    (await import("./mock")).mockCancelMoves();
  },
  async onEvent(cb: (s: MoveSnapshot) => void): Promise<() => void> {
    if (isTauri()) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<MoveSnapshot>("moves", (e) => cb(e.payload));
    }
    return (await import("./mock")).mockMovesSubscribe(cb);
  },
};

// ---------------------------------------------------------------- history & undo

export type BatchStatus = "running" | "completed" | "cancelled" | "interrupted" | "undone" | "partially_undone";
export type MoveStatus = "pending" | "moved" | "undoing" | "undone" | "missing";

export interface BatchSummary {
  id: string;
  startedAt: string;
  finishedAt: string | null;
  sourceFolder: string;
  fileCount: number;
  modelUsed: string | null;
  status: BatchStatus;
  moved: number;
  undone: number;
  missing: number;
  totalSize: number;
  categories: { category: string; count: number }[];
}

export interface MoveRow {
  id: number;
  batchId: string;
  fileName: string;
  originalFileName: string;
  movedFrom: string;
  movedTo: string;
  fileExt: string | null;
  fileKind: FileKind;
  fileSize: number;
  fileHash: string;
  category: string;
  aiConfidence: number | null;
  duplicateAction: "none" | "duplicates-folder" | "renamed";
  movedAt: string;
  status: MoveStatus;
  restoredTo: string | null;
  undoneAt: string | null;
}

export interface BatchQuery {
  search?: string;
  status?: string;
  category?: string;
  since?: string;
  limit?: number;
  offset?: number;
}

export type UndoTarget = { type: "batch"; batchId: string } | { type: "file"; moveId: number };
export type IssueKind = "missing" | "changed" | "occupied";
export type UndoChoice = "skip" | "rename" | "force";

export interface UndoIssue {
  moveId: number;
  fileName: string;
  movedFrom: string;
  movedTo: string;
  kinds: IssueKind[];
}

export interface UndoPreview {
  total: number;
  issues: UndoIssue[];
}

export interface UndoResult {
  restored: number;
  renamed: number;
  skipped: number;
  missing: number;
  failed: { moveId: number; fileName: string; code: string }[];
  foldersRemoved: number;
}

export const historyApi = {
  async list(query: BatchQuery): Promise<BatchSummary[]> {
    if (isTauri()) return invoke<BatchSummary[]>("list_batches", { query });
    return (await import("./mock")).mockBatches(query);
  },
  async get(batchId: string): Promise<BatchSummary | null> {
    if (isTauri()) return invoke<BatchSummary | null>("get_batch", { batchId });
    return (await import("./mock")).mockBatches({}).find((b) => b.id === batchId) ?? null;
  },
  async moves(batchId: string, search?: string): Promise<MoveRow[]> {
    if (isTauri()) return invoke<MoveRow[]>("batch_moves", { batchId, search: search || null });
    return (await import("./mock")).mockMoveRows(batchId, search);
  },
  async lastUndoable(): Promise<BatchSummary | null> {
    if (isTauri()) return invoke<BatchSummary | null>("last_undoable_batch");
    return (await import("./mock")).mockBatches({})[0] ?? null;
  },
  async undoPreview(target: UndoTarget): Promise<UndoPreview> {
    if (isTauri()) return invoke<UndoPreview>("undo_preview", { target });
    return (await import("./mock")).mockUndoPreview(target);
  },
  async undoApply(target: UndoTarget, choices: Record<number, UndoChoice>): Promise<UndoResult> {
    if (isTauri()) return invoke<UndoResult>("undo_apply", { target, choices });
    await new Promise((r) => setTimeout(r, 600));
    return { restored: 3, renamed: 0, skipped: 0, missing: 0, failed: [], foldersRemoved: 1 };
  },
  async exportTo(path: string, format: "csv" | "json"): Promise<number> {
    if (isTauri()) return invoke<number>("export_history", { path, format });
    return 0;
  },
  async openFolder(batchId: string): Promise<void> {
    if (isTauri()) return invoke("open_batch_folder", { batchId });
  },
  async reveal(moveId: number): Promise<void> {
    if (isTauri()) return invoke("reveal_move", { moveId });
  },
  async deleteAll(): Promise<number> {
    if (isTauri()) return invoke<number>("delete_history");
    return 0;
  },
};

// ---------------------------------------------------------------- showcase

export interface ListedFile {
  pathText: string;
  relPath: string;
  name: string;
  ext: string | null;
  kind: FileKind;
  size: number;
  modifiedMs: number | null;
  /** Sorted/Pinned/Recent only: the file is no longer at this path. */
  missing?: boolean;
  /** Sorted only: the category and sort it came from. */
  category?: string | null;
  batchId?: string | null;
  /** Sorted, pinned or last used (ms). */
  at?: number | null;
}

export type CollectionSource = "sorted" | "pinned" | "recent";

export interface Collection {
  files: ListedFile[];
  truncated: boolean;
}

export interface Listing {
  root: string;
  files: ListedFile[];
  truncated: boolean;
}

export type TransferMode = "move" | "copy";

export interface TransferSnapshot {
  jobId: string;
  mode: TransferMode;
  destination: string;
  state: MoveState;
  phase: "checking" | "working";
  error: JobError | null;
  progress: MoveSnapshot["progress"];
  failures: MoveSnapshot["failures"];
  alreadyThere: number;
  inHistory: boolean;
}

export const showcaseApi = {
  async list(folder: string, includeSubfolders: boolean): Promise<Listing> {
    if (isTauri()) return invoke<Listing>("showcase_list", { folder, includeSubfolders });
    return (await import("./mock")).mockListing(folder);
  },
  /** URL of a cached thumbnail, or null when this type has no preview. */
  async thumbnail(path: string, size: number): Promise<string | null> {
    if (!isTauri()) return null;
    const file = await invoke<string | null>("showcase_thumbnail", { path, size });
    if (!file) return null;
    const { convertFileSrc } = await import("@tauri-apps/api/core");
    return convertFileSrc(file);
  },
  async collection(source: CollectionSource): Promise<Collection> {
    if (isTauri()) return invoke<Collection>("showcase_collection", { source });
    return (await import("./mock")).mockCollection(source);
  },
  async recentFolders(): Promise<string[]> {
    if (isTauri()) return invoke<string[]>("showcase_recent_folders");
    return ["/Users/demo/Pictures/Wedding", "/Users/demo/Desktop"];
  },
  async pinned(): Promise<string[]> {
    if (isTauri()) return invoke<string[]>("showcase_pinned");
    return [];
  },
  async pin(path: string, pinned: boolean): Promise<void> {
    if (isTauri()) return invoke("showcase_pin", { path, pinned });
  },
  async markUsed(paths: string[]): Promise<void> {
    if (isTauri()) return invoke("showcase_mark_used", { paths });
  },
  /** Takes files off Recent; no paths clears Recent and recent folders. */
  async forgetRecent(paths: string[] = []): Promise<void> {
    if (isTauri()) return invoke("showcase_forget_recent", { paths });
  },
  /** Puts the files themselves on the system clipboard. */
  async copyFiles(paths: string[]): Promise<void> {
    if (isTauri()) return invoke("showcase_copy_files", { paths });
    throw { code: "notAvailable", message: "only in the app" } satisfies ApiError;
  },
  /** Native, copy-only drag out of the window. True when dropped somewhere. */
  async drag(files: string[]): Promise<boolean> {
    if (isTauri()) return invoke<boolean>("showcase_drag", { files });
    return false;
  },
  async open(path: string): Promise<void> {
    if (isTauri()) return invoke("showcase_open", { path });
  },
  async reveal(path: string): Promise<void> {
    if (isTauri()) return invoke("showcase_reveal", { path });
  },
  async transfer(files: string[], destination: string, mode: TransferMode): Promise<TransferSnapshot> {
    if (isTauri()) return invoke<TransferSnapshot>("showcase_transfer", { files, destination, mode });
    throw { code: "notAvailable", message: "only in the app" } satisfies ApiError;
  },
  async get(): Promise<TransferSnapshot | null> {
    if (isTauri()) return invoke<TransferSnapshot | null>("get_transfer");
    return null;
  },
  async cancel(jobId: string): Promise<void> {
    if (isTauri()) return invoke("cancel_transfer", { jobId });
  },
  async onTransfer(cb: (s: TransferSnapshot) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<TransferSnapshot>("transfer", (e) => cb(e.payload));
  },
  async openDestination(): Promise<void> {
    if (isTauri()) return invoke("open_transfer_destination");
  },
  async clearThumbnails(): Promise<number> {
    if (isTauri()) return invoke<number>("clear_thumbnail_cache");
    return 0;
  },
};

// ---------------------------------------------------------------- showcase: people

export const FACE_PACK_ID = "face-pack";

export interface FacePackStatus {
  install: InstallState;
  totalSize: number;
}

export type FaceJobState = "running" | "completed" | "cancelled" | "failed";

export interface FaceSnapshot {
  jobId: string;
  folder: string;
  includeSubfolders: boolean;
  state: FaceJobState;
  total: number;
  done: number;
  faces: number;
  error: string | null;
}

export interface PersonView {
  id: number;
  name: string | null;
  coverFaceId: number;
  paths: string[];
}

export const facesApi = {
  async packStatus(): Promise<FacePackStatus> {
    if (isTauri()) return invoke<FacePackStatus>("face_pack_status");
    return { install: { state: "notInstalled" }, totalSize: 38_928_942 };
  },
  async downloadPack(): Promise<void> {
    if (isTauri()) return invoke("download_face_pack");
  },
  async cancelPack(): Promise<void> {
    if (isTauri()) return invoke("cancel_face_pack");
  },
  async start(folder: string, includeSubfolders: boolean): Promise<FaceSnapshot> {
    if (isTauri()) return invoke<FaceSnapshot>("start_face_index", { folder, includeSubfolders });
    throw { code: "notAvailable", message: "only in the app" } satisfies ApiError;
  },
  async get(): Promise<FaceSnapshot | null> {
    if (isTauri()) return invoke<FaceSnapshot | null>("get_face_index");
    return null;
  },
  async cancel(jobId: string): Promise<void> {
    if (isTauri()) return invoke("cancel_face_index", { jobId });
  },
  async onEvent(cb: (s: FaceSnapshot) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<FaceSnapshot>("faces", (e) => cb(e.payload));
  },
  async people(folder: string): Promise<PersonView[]> {
    if (isTauri()) return invoke<PersonView[]>("list_people", { folder });
    return [];
  },
  async faceCrop(faceId: number): Promise<string | null> {
    if (!isTauri()) return null;
    const file = await invoke<string | null>("face_crop", { faceId });
    if (!file) return null;
    const { convertFileSrc } = await import("@tauri-apps/api/core");
    return convertFileSrc(file);
  },
  async rename(personId: number, name: string | null): Promise<void> {
    if (isTauri()) return invoke("rename_person", { personId, name });
  },
  async merge(into: number, from: number): Promise<void> {
    if (isTauri()) return invoke("merge_people", { into, from });
  },
  /** "Not this person" for these photos. Returns how many faces were taken away. */
  async removeFromPerson(person: number, paths: string[]): Promise<number> {
    if (isTauri()) return invoke<number>("remove_from_person", { person, paths });
    return 0;
  },
  async deleteAll(): Promise<number> {
    if (isTauri()) return invoke<number>("delete_face_data");
    return 0;
  },
};

// ---------------------------------------------------------------- settings: storage, reset

export interface DirUsage {
  bytes: number;
  files: number;
}

export interface StorageInfo {
  dataDir: string;
  dbBytes: number;
  thumbs: DirUsage;
  models: DirUsage;
  logs: DirUsage;
  /** Files whose AI answer is remembered. */
  cacheEntries: number;
}

export const storageApi = {
  async info(): Promise<StorageInfo> {
    if (isTauri()) return invoke<StorageInfo>("storage_info");
    const none = { bytes: 0, files: 0 };
    return { dataDir: "~/Library/Application Support/bowerly", dbBytes: 0, thumbs: none, models: none, logs: none, cacheEntries: 0 };
  },
  async openDataFolder(): Promise<void> {
    if (isTauri()) return invoke("open_data_folder");
  },
  async clearClassificationCache(): Promise<number> {
    if (isTauri()) return invoke<number>("clear_classification_cache");
    return 0;
  },
  /** Erases Bowerly's data and restarts the app; resolves only if the restart is refused. */
  async resetApp(keepModels: boolean): Promise<void> {
    if (isTauri()) return invoke("reset_app", { keepModels });
    localStorage.clear();
    location.reload();
  },
};

// ---------------------------------------------------------------- about

export interface ModelLicense {
  id: string;
  name: string;
  homepage: string;
  license: { id: string; name: string; url: string };
  installed: boolean;
}

export const aboutApi = {
  async thirdPartyModels(): Promise<ModelLicense[]> {
    if (isTauri()) return invoke<ModelLicense[]>("third_party_models");
    const { models } = (await import("./mock")).mockCatalog();
    return models.map((m) => ({ id: m.id, name: m.name, homepage: m.homepage, license: m.license, installed: false }));
  },
};

/** Opens an http(s) link in the browser, or a mailto: link in the mail app (the WebView never loads either). */
export async function openExternal(url: string) {
  if (!/^(https?:\/\/|mailto:)/.test(url)) return;
  if (isTauri()) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else window.open(url, "_blank", "noopener");
}

/** Maps an error thrown by `invoke` to its stable code. */
export function errorCode(e: unknown): string {
  return typeof e === "object" && e !== null && "code" in e && typeof (e as ApiError).code === "string"
    ? (e as ApiError).code
    : "generic";
}

// ---------------------------------------------------------------- categories (Categories page)

export interface CategoryRow extends Category {
  /** The user's folder name; null = the translated name of a built-in category. */
  folderName: string | null;
  /** Ships with Bowerly: has a translated name and comes back with "Restore defaults". */
  builtin: boolean;
  /** Can be renamed but not deleted (Sensitive, Screenshots). */
  system: boolean;
}

export interface CategoryPreset {
  id: number;
  /** Empty for the built-in preset until renamed. */
  name: string;
  builtin: boolean;
  active: boolean;
  count: number;
}

export interface CategoriesState {
  presets: CategoryPreset[];
  categories: CategoryRow[];
  /** Custom folder names by category id, including deleted categories (for History). */
  names: Record<string, string>;
}

export interface CategoryInput {
  id: string | null;
  method: Method;
  description: string;
  kinds: FileKind[];
  folderName: string | null;
}

/** Longest folder or preset name (matches the backend). */
export const MAX_CATEGORY_NAME = 60;
/** Longest English description (matches the backend). */
export const MAX_CATEGORY_DESCRIPTION = 400;

const categoryCall = async (cmd: string, args?: Record<string, unknown>): Promise<CategoriesState> => {
  if (isTauri()) return invoke<CategoriesState>(cmd, args);
  return (await import("./mock")).mockCategoriesCall(cmd);
};

export const categoriesApi = {
  state: () => categoryCall("categories_state"),
  save: (input: CategoryInput) => categoryCall("save_category", { input }),
  remove: (id: string) => categoryCall("delete_category", { id }),
  reorder: (method: Method, ids: string[]) => categoryCall("reorder_categories", { method, ids }),
  restoreDefaults: () => categoryCall("restore_default_categories"),
  createPreset: (name: string) => categoryCall("create_category_preset", { name }),
  renamePreset: (id: number, name: string) => categoryCall("rename_category_preset", { id, name }),
  activatePreset: (id: number) => categoryCall("activate_category_preset", { id }),
  removePreset: (id: number) => categoryCall("delete_category_preset", { id }),
};
