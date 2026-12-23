//! Setup-wizard commands: hardware, model catalog, download control, self-test.

use crate::download::DownloadManager;
use crate::error::AppResult;
use crate::hardware::{self, HardwareInfo};
use crate::inference::{selftest, state::InferenceState};
use crate::model_link::{self, LinkOutcome};
use crate::models::{self, Catalog, CatalogView, InstallState};
use crate::paths::AppPaths;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

pub const DOWNLOAD_EVENT: &str = "model-download";

#[tauri::command]
pub async fn get_hardware(paths: State<'_, AppPaths>) -> AppResult<HardwareInfo> {
    let dir = paths.models_dir.clone();
    Ok(tauri::async_runtime::spawn_blocking(move || hardware::detect(&dir)).await?)
}

#[tauri::command]
pub async fn get_model_catalog(paths: State<'_, AppPaths>) -> AppResult<CatalogView> {
    let dir = paths.models_dir.clone();
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let hw = hardware::detect(&dir);
        models::catalog_view(&Catalog::bundled(), &dir, &hw)
    })
    .await?)
}

#[tauri::command]
pub fn start_model_download(
    app: AppHandle,
    mgr: State<'_, Arc<DownloadManager>>,
    model_id: String,
) -> AppResult<()> {
    let model = Catalog::bundled().get(&model_id)?.clone();
    // Downloading replaces linked files that went missing.
    models::clear_link(mgr.models_root(), &model.id)?;
    let sink = Arc::new(move |p| {
        let _ = app.emit(DOWNLOAD_EVENT, p);
    });
    mgr.start(model, sink)
}

#[tauri::command]
pub fn pause_model_download(mgr: State<'_, Arc<DownloadManager>>, model_id: String) {
    mgr.pause(&model_id);
}

#[tauri::command]
pub fn cancel_model_download(
    mgr: State<'_, Arc<DownloadManager>>,
    model_id: String,
) -> AppResult<()> {
    Catalog::bundled().get(&model_id)?; // validate id before touching disk
    mgr.cancel(&model_id)
}

#[tauri::command]
pub fn delete_model(
    mgr: State<'_, Arc<DownloadManager>>,
    inference: State<'_, InferenceState>,
    model_id: String,
) -> AppResult<()> {
    Catalog::bundled().get(&model_id)?;
    if inference
        .loaded_model()
        .is_some_and(|(id, _)| id == model_id)
    {
        inference.unload(); // release file handles (needed on Windows) before deleting
    }
    mgr.delete(&model_id)
}

pub const LINK_EVENT: &str = "model-link";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkProgress {
    done_bytes: u64,
    total_bytes: u64,
}

/// "Use a model already on this computer": checks the picked files against the
/// catalog (SHA256, emitting `model-link` progress) and, when a whole model is
/// found, uses those files in place. Nothing is copied, moved or changed.
#[tauri::command]
pub async fn link_model_files(
    app: AppHandle,
    paths: State<'_, AppPaths>,
    mgr: State<'_, Arc<DownloadManager>>,
    files: Vec<String>,
) -> AppResult<LinkOutcome> {
    if files.is_empty() || files.len() > 16 {
        return Err(crate::error::AppError::Invalid("pick 1 to 16 files".into()));
    }
    let picked: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
    // App Store build: a model used in place still loads after a relaunch.
    let access = app.state::<crate::access::Access>();
    for p in &picked {
        access.remember(p);
    }
    let root = paths.models_dir.clone();
    let catalog = Catalog::bundled();
    // A model downloading right now keeps its download.
    let busy: Vec<String> = catalog
        .models
        .iter()
        .filter(|m| mgr.is_active(&m.id))
        .map(|m| m.id.clone())
        .collect();
    let outcome = tauri::async_runtime::spawn_blocking(move || -> AppResult<LinkOutcome> {
        let mut last = std::time::Instant::now();
        let mut hash = |p: &Path| {
            model_link::sha256(p, &mut |done, total| {
                if done == total || last.elapsed().as_millis() >= 100 {
                    last = std::time::Instant::now();
                    let _ = app.emit(
                        LINK_EVENT,
                        LinkProgress {
                            done_bytes: done,
                            total_bytes: total,
                        },
                    );
                }
            })
        };
        let (outcome, found) = model_link::find(&catalog, &picked, &mut hash);
        if let Some(found) = &found {
            if busy.contains(&found.model_id) {
                return Err(crate::error::AppError::Invalid(
                    "model is downloading".into(),
                ));
            }
            if !model_link::apply(&catalog, &root, found)? {
                return Ok(LinkOutcome::AlreadyInstalled {
                    model_id: found.model_id.clone(),
                });
            }
        }
        Ok(outcome)
    })
    .await??;
    Ok(outcome)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestCheck {
    /// Stable id the UI maps to a translated label: "files" | "format" | "inference"
    pub id: String,
    pub ok: bool,
    pub detail: Option<String>,
    /// Inference check only: what the model answered, and how.
    pub category: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub gpu: Option<bool>,
}

impl SelfTestCheck {
    fn simple(id: &str, ok: bool) -> Self {
        Self {
            id: id.into(),
            ok,
            detail: None,
            category: None,
            elapsed_ms: None,
            gpu: None,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestResult {
    pub ok: bool,
    pub checks: Vec<SelfTestCheck>,
}

/// Self-test: files verified, GGUF format, then load the model and classify
/// the bundled receipt screenshot. The last step proves vision works end to end.
#[tauri::command]
pub async fn model_self_test(
    paths: State<'_, AppPaths>,
    inference: State<'_, InferenceState>,
    model_id: String,
) -> AppResult<SelfTestResult> {
    let model = Catalog::bundled().get(&model_id)?.clone();
    let root = paths.models_dir.clone();
    let mut result = tauri::async_runtime::spawn_blocking(move || {
        let mut checks = Vec::new();
        let installed = models::install_state(&root, &model) == InstallState::Installed;
        checks.push(SelfTestCheck::simple("files", installed));
        let gguf = installed
            && model.files.iter().all(|f| {
                let mut magic = [0u8; 4];
                models::file_path(&root, &model, &f.role)
                    .ok_or_else(|| std::io::Error::other("no such role"))
                    .and_then(std::fs::File::open)
                    .and_then(|mut h| h.read_exact(&mut magic))
                    .map(|_| &magic == b"GGUF")
                    .unwrap_or(false)
            });
        checks.push(SelfTestCheck::simple("format", gguf));
        SelfTestResult {
            ok: checks.iter().all(|c| c.ok),
            checks,
        }
    })
    .await?;
    if !result.ok {
        return Ok(result);
    }

    let outcome = match inference.ensure(&paths.models_dir, &model_id).await {
        Ok(engine) => selftest::run(&engine).await.map(|c| (c, engine.info.gpu)),
        Err(e) => Err(e),
    };
    let check = match outcome {
        Ok((c, gpu)) => {
            log::info!("self-test: {c:?} (gpu: {gpu})");
            // A wrong answer from a small model is not a broken install; report it in `detail`.
            SelfTestCheck {
                category: Some(c.category),
                elapsed_ms: Some(c.elapsed_ms),
                gpu: Some(gpu),
                ..SelfTestCheck::simple("inference", true)
            }
        }
        Err(e) => {
            log::error!("self-test inference failed: {e}");
            SelfTestCheck {
                detail: Some(e.to_string()),
                ..SelfTestCheck::simple("inference", false)
            }
        }
    };
    result.ok = check.ok;
    result.checks.push(check);
    Ok(result)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub model_id: Option<String>,
    pub gpu: bool,
}

#[tauri::command]
pub fn engine_status(inference: State<'_, InferenceState>) -> EngineStatus {
    match inference.loaded_model() {
        Some((id, e)) => EngineStatus {
            model_id: Some(id),
            gpu: e.info.gpu,
        },
        None => EngineStatus {
            model_id: None,
            gpu: false,
        },
    }
}

#[tauri::command]
pub fn unload_engine(inference: State<'_, InferenceState>) {
    inference.unload();
}
