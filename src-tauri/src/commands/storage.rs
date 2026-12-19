//! Settings → Storage: what Bowerly keeps on disk, opening that folder, and
//! "Reset app".

use super::sort::DbSlot;
use crate::error::{AppError, AppResult};
use crate::inference::state::InferenceState;
use crate::jobs::moving::FsLock;
use crate::paths::AppPaths;
use crate::storage::{self, DirUsage, ResetRequest};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub data_dir: String,
    pub db_bytes: u64,
    pub thumbs: DirUsage,
    pub models: DirUsage,
    pub logs: DirUsage,
    /// Files whose AI answer is remembered (skipped when sorted again).
    pub cache_entries: u64,
}

#[tauri::command]
pub async fn storage_info(
    app: AppHandle,
    paths: State<'_, AppPaths>,
    db: State<'_, DbSlot>,
) -> AppResult<StorageInfo> {
    let paths = paths.inner().clone();
    let log_dir = app.path().app_log_dir().ok();
    let db = db.0.as_ref().ok().cloned();
    tauri::async_runtime::spawn_blocking(move || StorageInfo {
        data_dir: paths.data_dir.to_string_lossy().into_owned(),
        db_bytes: storage::db_bytes(&paths.data_dir.join("bowerly.db")),
        thumbs: storage::dir_usage(&paths.thumbs_dir),
        models: storage::dir_usage(&paths.models_dir),
        logs: log_dir.map(|d| storage::dir_usage(&d)).unwrap_or_default(),
        cache_entries: db.and_then(|db| db.cache_count().ok()).unwrap_or(0),
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))
}

/// Opens Bowerly's app-data folder in Finder/Explorer.
#[tauri::command]
pub fn open_data_folder(app: AppHandle, paths: State<'_, AppPaths>) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(paths.data_dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::Invalid(e.to_string()))
}

/// Erases everything Bowerly stored (optionally keeping downloaded models) and
/// restarts. Refused while files are being moved, copied or restored, because
/// the history of a half-finished move must not be lost.
#[tauri::command]
pub fn reset_app(
    app: AppHandle,
    lock: State<'_, FsLock>,
    paths: State<'_, AppPaths>,
    inference: State<'_, InferenceState>,
    keep_models: bool,
) -> AppResult<()> {
    let guard = lock
        .try_acquire()
        .ok_or_else(|| AppError::coded("busy", "a move, copy or undo is running; reset later"))?;
    storage::request_reset(&paths.data_dir, ResetRequest { keep_models })?;
    // Nothing may move files between now and the restart.
    std::mem::forget(guard);
    inference.unload();
    if let Ok(dir) = app.path().app_log_dir() {
        storage::clear_logs(&dir);
    }
    log::info!("reset requested (keep models: {keep_models}); restarting");
    app.request_restart();
    Ok(())
}
