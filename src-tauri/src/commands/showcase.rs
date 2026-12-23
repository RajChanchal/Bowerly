//! Showcase commands: browse any folder (no sorting), thumbnails, and moving or
//! copying the files the user selected.
//!
//! Unlike sorting, the UI sends file paths here. Every path must lie inside a
//! folder the user listed in this session, so the WebView can't reach
//! arbitrary files even if it were compromised.

use super::moves::db_of;
use super::sort::DbSlot;
use crate::core::mover::{self, BatchSpec, MoveFailure, Progress};
use crate::error::{AppError, AppResult};
use crate::jobs::analysis::JobError;
use crate::jobs::moving::{FsLock, MoveState};
use crate::paths::AppPaths;
use crate::scan;
use crate::showcase::browse::{self, Listing};
use crate::showcase::collect::{self, Collection, Entry, Source};
use crate::showcase::transfer::{self, Mode};
use crate::showcase::{share, thumbs};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Semaphore;

pub const EVENT: &str = "transfer";

pub struct ShowcaseState {
    /// Folders listed this session (canonical).
    roots: Mutex<Vec<PathBuf>>,
    /// Single files listed this session from Sorted/Pinned/Recent (canonical).
    files: Mutex<HashSet<PathBuf>>,
    /// Thumbnail decoding is CPU-heavy: a few at a time keeps the UI smooth.
    thumbs: Semaphore,
    job: Mutex<Option<Arc<TransferJob>>>,
}

impl Default for ShowcaseState {
    fn default() -> Self {
        Self {
            roots: Mutex::default(),
            files: Mutex::default(),
            thumbs: Semaphore::new(4),
            job: Mutex::default(),
        }
    }
}

impl ShowcaseState {
    fn allow(&self, root: &Path) {
        let mut r = self.roots.lock().unwrap_or_else(|e| e.into_inner());
        if !r.iter().any(|p| p == root) {
            r.push(root.to_path_buf());
        }
    }

    fn allow_files(&self, files: impl IntoIterator<Item = PathBuf>) {
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(files);
    }

    /// The canonical path of `p` if it is inside a listed folder or was
    /// listed itself.
    fn check(&self, p: &str) -> AppResult<PathBuf> {
        let canon = std::fs::canonicalize(p)
            .map_err(|_| AppError::coded("fileMissing", "the file is no longer there"))?;
        let listed = self
            .files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&canon);
        let r = self.roots.lock().unwrap_or_else(|e| e.into_inner());
        if listed || r.iter().any(|root| canon.starts_with(root)) {
            Ok(canon)
        } else {
            Err(AppError::coded(
                "notAllowed",
                "that file isn't in a listed folder",
            ))
        }
    }

    fn current(&self) -> Option<Arc<TransferJob>> {
        self.job.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
}

#[tauri::command]
pub async fn showcase_list(
    app: AppHandle,
    state: State<'_, ShowcaseState>,
    paths: State<'_, AppPaths>,
    db: State<'_, DbSlot>,
    folder: String,
    include_subfolders: bool,
) -> AppResult<Listing> {
    let home = crate::access::real_home();
    let data = paths.data_dir.clone();
    let listing = blocking(move || {
        browse::list_folder(
            Path::new(&folder),
            include_subfolders,
            home.as_deref(),
            &data,
        )
        .map_err(|e| AppError::coded(e.code(), e.to_string()))
    })
    .await?;
    state.allow(Path::new(&listing.root));
    // App Store build: Recent and Pinned still work after a relaunch.
    app.state::<crate::access::Access>()
        .remember(Path::new(&listing.root));
    if let Ok(db) = db_of(&db) {
        let root = listing.root.clone();
        let _ = blocking(move || Ok(db.touch_folder(&root)?)).await;
    }
    Ok(listing)
}

/// Sorted by Bowerly, Pinned or Recent. Files that are gone are listed as missing.
#[tauri::command]
pub async fn showcase_collection(
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    source: Source,
) -> AppResult<Collection> {
    let db = db_of(&db)?;
    let (files, canon, truncated) = blocking(move || {
        let entries: Vec<Entry> = match source {
            Source::Sorted => db
                .sorted_files()?
                .into_iter()
                .map(|r| Entry {
                    path: r.path,
                    category: Some(r.category),
                    batch_id: Some(r.batch_id),
                    at: Some(r.moved_at_ms),
                    size: r.size,
                    mtime_ms: r.mtime_ms,
                })
                .collect(),
            Source::Pinned => db
                .pinned_files()?
                .into_iter()
                .map(|(path, at)| Entry {
                    path,
                    at: Some(at),
                    ..Default::default()
                })
                .collect(),
            Source::Recent => db
                .recent_files()?
                .into_iter()
                .map(|(path, at)| Entry {
                    path,
                    at: Some(at),
                    ..Default::default()
                })
                .collect(),
        };
        let truncated = entries.len() as i64 >= crate::db::showcase::MAX_SORTED;
        let (files, canon) = collect::resolve(entries);
        Ok((files, canon, truncated))
    })
    .await?;
    state.allow_files(canon);
    Ok(Collection { files, truncated })
}

/// Folders opened in the Showcase lately that still exist, newest first.
#[tauri::command]
pub async fn showcase_recent_folders(db: State<'_, DbSlot>) -> AppResult<Vec<String>> {
    let db = db_of(&db)?;
    blocking(move || {
        Ok(db
            .recent_folders()?
            .into_iter()
            .filter(|p| Path::new(p).is_dir())
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn showcase_pin(
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    path: String,
    pinned: bool,
) -> AppResult<()> {
    let db = db_of(&db)?;
    if pinned {
        state.check(&path)?;
    }
    blocking(move || {
        if pinned {
            db.pin_file(&path)?;
        } else {
            db.unpin_file(&path)?;
        }
        Ok(())
    })
    .await
}

/// Pinned paths (for the pin marks on tiles).
#[tauri::command]
pub async fn showcase_pinned(db: State<'_, DbSlot>) -> AppResult<Vec<String>> {
    let db = db_of(&db)?;
    blocking(move || Ok(db.pinned_files()?.into_iter().map(|(p, _)| p).collect())).await
}

/// Records files as just shared (Copy path happens in the UI).
#[tauri::command]
pub async fn showcase_mark_used(
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    paths: Vec<String>,
) -> AppResult<()> {
    let ok: Vec<String> = paths
        .into_iter()
        .filter(|p| state.check(p).is_ok())
        .collect();
    mark_used(&db, ok).await;
    Ok(())
}

/// Takes files off the Recent list, or clears it (with its folders) when
/// `paths` is empty.
#[tauri::command]
pub async fn showcase_forget_recent(db: State<'_, DbSlot>, paths: Vec<String>) -> AppResult<()> {
    let db = db_of(&db)?;
    blocking(move || {
        if paths.is_empty() {
            db.clear_recent()?;
        } else {
            db.forget_recent(&paths)?;
        }
        Ok(())
    })
    .await
}

async fn mark_used(db: &DbSlot, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    if let Ok(db) = db_of(db) {
        let _ = blocking(move || Ok(db.touch_recent(&paths)?)).await;
    }
}

/// "Copy file": the files themselves go on the system clipboard.
#[tauri::command]
pub async fn showcase_copy_files(
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    paths: Vec<String>,
) -> AppResult<()> {
    let files = paths
        .iter()
        .map(|p| state.check(p))
        .collect::<AppResult<Vec<_>>>()?;
    blocking(move || {
        share::copy_files(&files).map_err(|e| {
            log::warn!("copy files to clipboard: {e}");
            AppError::coded("clipboard", "the files couldn't be put on the clipboard")
        })
    })
    .await?;
    mark_used(&db, paths).await;
    Ok(())
}

/// Drag-out: a native drag of the files into another app. Always a copy:
/// the drag offers the original files, never moves or deletes them. Resolves
/// to true when they were dropped somewhere.
#[cfg(any(target_os = "macos", windows))]
#[tauri::command]
pub async fn showcase_drag(
    app: AppHandle,
    window: tauri::Window,
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    paths: State<'_, AppPaths>,
    files: Vec<String>,
) -> AppResult<bool> {
    let picked = files
        .iter()
        .map(|p| state.check(p))
        .collect::<AppResult<Vec<_>>>()?;
    let Some(first) = picked.first() else {
        return Err(AppError::coded("nothingToMove", "no files are selected"));
    };
    log::info!("drag out of {} file(s) starting", picked.len());
    let thumb = thumbs::cached(&paths.thumbs_dir, first, 256);
    let picture = share::drag_picture(thumb.as_deref());
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<bool, String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let send = move |tx: &Arc<Mutex<Option<_>>>, r| {
        if let Some(t) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = tokio::sync::oneshot::Sender::send(t, r);
        }
    };
    let done = tx.clone();
    app.run_on_main_thread(move || {
        let started = drag::start_drag(
            &window,
            drag::DragItem::Files(picked),
            drag::Image::Raw(picture),
            move |result, _| send(&done, Ok(matches!(result, drag::DragResult::Dropped))),
            drag::Options {
                mode: drag::DragMode::Copy,
                ..Default::default()
            },
        );
        if let Err(e) = started {
            send(&tx, Err(e.to_string()));
        }
    })
    .map_err(|e| AppError::Invalid(e.to_string()))?;
    let dropped = rx
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
        .map_err(|e| {
            log::warn!("drag out: {e}");
            AppError::coded("notAvailable", "dragging files out isn't available")
        })?;
    log::info!(
        "drag out ended: {}",
        if dropped { "dropped" } else { "cancelled" }
    );
    if dropped {
        mark_used(&db, files).await;
    }
    Ok(dropped)
}

#[cfg(not(any(target_os = "macos", windows)))]
#[tauri::command]
pub async fn showcase_drag(_files: Vec<String>) -> AppResult<bool> {
    Err(AppError::coded(
        "notAvailable",
        "dragging files out isn't available here; use Copy file",
    ))
}

/// Path of a cached JPEG thumbnail (for `convertFileSrc`), or `None` when the
/// type has no preview here.
#[tauri::command]
pub async fn showcase_thumbnail(
    state: State<'_, ShowcaseState>,
    paths: State<'_, AppPaths>,
    path: String,
    size: u32,
) -> AppResult<Option<String>> {
    let file = state.check(&path)?;
    let cache = paths.thumbs_dir.clone();
    let _permit = state
        .thumbs
        .acquire()
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    blocking(move || {
        Ok(thumbs::get_or_make(&cache, &file, size)
            .unwrap_or_else(|e| {
                log::debug!("no thumbnail for {}: {e}", crate::logging::path(&file));
                None
            })
            .map(|p| p.to_string_lossy().into_owned()))
    })
    .await
}

#[tauri::command]
pub async fn clear_thumbnail_cache(paths: State<'_, AppPaths>) -> AppResult<u64> {
    let dir = paths.thumbs_dir.clone();
    blocking(move || Ok(thumbs::clear(&dir)?)).await
}

#[tauri::command]
pub async fn showcase_open(
    app: AppHandle,
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    path: String,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let p = state.check(&path)?;
    app.opener()
        .open_path(p.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    mark_used(&db, vec![path]).await;
    Ok(())
}

#[tauri::command]
pub fn showcase_reveal(
    app: AppHandle,
    state: State<'_, ShowcaseState>,
    path: String,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let p = state.check(&path)?;
    app.opener()
        .reveal_item_in_dir(&p)
        .map_err(|e| AppError::Invalid(e.to_string()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSnapshot {
    /// Also the History batch id for moves.
    pub job_id: String,
    pub mode: Mode,
    pub destination: String,
    pub state: MoveState,
    /// checking (reading and hashing) → working (moving or copying)
    pub phase: &'static str,
    pub error: Option<JobError>,
    pub progress: Progress,
    pub failures: Vec<MoveFailure>,
    /// Picked files that were already in the destination folder.
    pub already_there: u32,
    pub in_history: bool,
}

pub struct TransferJob {
    id: String,
    cancel: AtomicBool,
    snap: Mutex<TransferSnapshot>,
    app: AppHandle,
}

impl TransferJob {
    fn snapshot(&self) -> TransferSnapshot {
        self.snap.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn update(&self, f: impl FnOnce(&mut TransferSnapshot)) {
        let s = {
            let mut s = self.snap.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut s);
            s.clone()
        };
        let _ = self.app.emit(EVENT, &s);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

// Tauri command parameters are its IPC arguments and injected state.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn showcase_transfer(
    app: AppHandle,
    state: State<'_, ShowcaseState>,
    db: State<'_, DbSlot>,
    lock: State<'_, FsLock>,
    paths: State<'_, AppPaths>,
    files: Vec<String>,
    destination: String,
    mode: Mode,
) -> AppResult<TransferSnapshot> {
    if files.is_empty() {
        return Err(AppError::coded("nothingToMove", "no files are selected"));
    }
    let home = crate::access::real_home();
    let dest = match scan::guard_root(Path::new(&destination), home.as_deref(), &paths.data_dir) {
        Ok(p) => p,
        Err(scan::RootRefusal::HomeFolder) => std::fs::canonicalize(&destination)?,
        Err(e) => return Err(AppError::coded(e.code(), e.to_string())),
    };
    // App Store build: moved files can still be restored after a relaunch.
    app.state::<crate::access::Access>().remember(&dest);
    let picked = files
        .iter()
        .enumerate()
        .map(|(i, f)| Ok((i as u32, state.check(f)?)))
        .collect::<AppResult<Vec<_>>>()?;
    // The paths as the UI knows them (pins and recents are stored this way).
    let picked_text = files;
    // Moves are recorded in History; copies don't touch the originals, so
    // they can run alongside nothing but don't need the database.
    let db = match mode {
        Mode::Move => Some(db_of(&db)?),
        Mode::Copy => None,
    };
    let guard = lock
        .try_acquire()
        .ok_or_else(|| AppError::coded("busy", "files are already being moved or restored"))?;
    let plan = {
        let dest = dest.clone();
        blocking(move || Ok(transfer::plan(&dest, &picked)?)).await?
    };

    let job = Arc::new(TransferJob {
        id: uuid::Uuid::new_v4().to_string(),
        cancel: AtomicBool::new(false),
        snap: Mutex::new(TransferSnapshot {
            job_id: String::new(),
            mode,
            destination: dest.to_string_lossy().into_owned(),
            state: MoveState::Running,
            phase: "checking",
            error: None,
            progress: Progress {
                total: plan.items.len() as u32,
                ..Default::default()
            },
            failures: vec![],
            already_there: plan.already_there.len() as u32,
            in_history: false,
        }),
        app: app.clone(),
    });
    job.snap.lock().unwrap_or_else(|e| e.into_inner()).job_id = job.id.clone();
    *state.job.lock().unwrap_or_else(|e| e.into_inner()) = Some(job.clone());
    let first = job.snapshot();

    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let mut last = std::time::Instant::now();
        let mut throttled = |job: &TransferJob, f: &dyn Fn(&mut TransferSnapshot)| {
            if last.elapsed().as_millis() >= 100 {
                last = std::time::Instant::now();
                job.update(f);
            }
        };
        let (meta, unreadable) =
            transfer::prepare(&plan.items, &|| job.cancelled(), &mut |i, name| {
                throttled(&job, &|s| {
                    s.progress.done = i;
                    s.progress.current = Some(name.to_string());
                });
            });
        let ready: Vec<_> = plan
            .items
            .iter()
            .filter(|m| meta.contains_key(&m.id))
            .cloned()
            .collect();
        job.update(|s| {
            s.phase = "working";
            s.progress = Progress {
                total: plan.items.len() as u32,
                done: unreadable.len() as u32,
                failed: unreadable.len() as u32,
                ..Default::default()
            };
            s.failures = unreadable.clone();
        });
        let base = unreadable.len() as u32;
        let dest_text = dest.to_string_lossy().into_owned();
        let mut report = |p: &Progress| {
            let p = Progress {
                total: base + p.total,
                done: base + p.done,
                failed: base + p.failed,
                moved: p.moved,
                current: p.current.clone(),
            };
            throttled(&job, &|s| s.progress = p.clone());
        };
        let result = match &db {
            Some(db) => mover::run_batch(
                db,
                BatchSpec {
                    id: &job.id,
                    source_folder: &dest_text,
                    model_used: None,
                },
                &ready,
                &[],
                &meta,
                &|| job.cancelled(),
                &mut report,
            )
            .map(|o| {
                // Pins, recents and faces follow the files to their new place.
                let to: std::collections::HashMap<u32, &crate::core::planner::PlannedMove> =
                    ready.iter().map(|m| (m.id, m)).collect();
                let moved: Vec<(String, String)> = o
                    .moved
                    .iter()
                    .filter_map(|(id, _)| to.get(id))
                    .map(|m| {
                        let from = &picked_text[m.id as usize];
                        (from.clone(), m.to.to_string_lossy().into_owned())
                    })
                    .collect();
                if let Err(e) = db.relink_paths(&moved) {
                    log::warn!("relink moved paths: {e}");
                }
                (o.moved.len() as u32, o.failures, o.cancelled, o.batch_kept)
            })
            .map_err(|e| e.to_string()),
            None => {
                let o = transfer::copy_all(&ready, &meta, &|| job.cancelled(), &mut report);
                Ok((o.copied, o.failures, o.cancelled, false))
            }
        };
        match result {
            Ok((done, failures, cancelled, kept)) => {
                log::info!(
                    "showcase {:?} {}: {} done, {} failed",
                    mode,
                    job.id,
                    done,
                    failures.len() + unreadable.len()
                );
                job.update(|s| {
                    s.failures.extend(failures);
                    s.progress.current = None;
                    s.progress.moved = done;
                    s.progress.failed = s.failures.len() as u32;
                    s.progress.done = if cancelled {
                        done + s.progress.failed
                    } else {
                        s.progress.total
                    };
                    s.in_history = kept;
                    s.state = if cancelled {
                        MoveState::Cancelled
                    } else {
                        MoveState::Completed
                    };
                });
            }
            Err(e) => {
                log::error!("showcase transfer {} failed: {e}", job.id);
                job.update(|s| {
                    s.state = MoveState::Failed;
                    s.error = Some(JobError {
                        code: "database".into(),
                        message: e,
                    });
                });
            }
        }
    });
    Ok(first)
}

#[tauri::command]
pub fn get_transfer(state: State<'_, ShowcaseState>) -> Option<TransferSnapshot> {
    state.current().map(|j| j.snapshot())
}

#[tauri::command]
pub fn cancel_transfer(state: State<'_, ShowcaseState>, job_id: String) {
    if let Some(j) = state.current().filter(|j| j.id == job_id) {
        j.cancel.store(true, Ordering::SeqCst);
    }
}

/// Opens the folder the last copy or move went to.
#[tauri::command]
pub fn open_transfer_destination(app: AppHandle, state: State<'_, ShowcaseState>) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let job = state
        .current()
        .ok_or_else(|| AppError::coded("notFound", "nothing was moved or copied"))?;
    let dest = job.snapshot().destination;
    app.opener()
        .open_path(dest, None::<&str>)
        .map_err(|_| AppError::coded("folderNotFound", "the folder no longer exists"))
}
