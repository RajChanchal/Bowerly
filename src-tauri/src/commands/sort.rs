//! Sort commands: analysis (the dry-run plan). Moving is in `moves`.

use crate::classify::{AnalyzeCtx, EngineClassifier};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::inference::state::InferenceState;
use crate::jobs::analysis::{self, AnalysisEvent, Job, JobState, Snapshot};
use crate::jobs::{AnalysisManager, FsLock};
use crate::paths::AppPaths;
use crate::scan::{self, ScanOptions};
use crate::settings::SettingsStore;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

/// The app's database, or why it couldn't be opened (the app still runs; the
/// classification cache is then disabled).
pub struct DbSlot(pub Result<Arc<Db>, String>);

// Tauri command parameters are its IPC arguments and injected state.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn start_analysis(
    app: AppHandle,
    manager: State<'_, AnalysisManager>,
    settings: State<'_, SettingsStore>,
    paths: State<'_, AppPaths>,
    fs_lock: State<'_, FsLock>,
    folder: String,
    include_subfolders: bool,
    sorted_folder_names: Vec<String>,
    use_ai: bool,
) -> AppResult<Snapshot> {
    if fs_lock.is_held() {
        return Err(AppError::coded("busy", "files are being moved or restored"));
    }
    let home = crate::access::real_home();
    let root = scan::guard_root(&PathBuf::from(&folder), home.as_deref(), &paths.data_dir)
        .map_err(|e| AppError::coded(e.code(), e.to_string()))?;
    // App Store build: keep access to the folder for History's undo after a relaunch.
    app.state::<crate::access::Access>().remember(&root);
    let s = settings.get();
    let model_id = match (use_ai, s.active_model_id.clone()) {
        (true, None) => return Err(AppError::coded("noModel", "no AI model is set up")),
        (_, m) => m.unwrap_or_default(),
    };

    let sink: analysis::Sink = {
        let app = app.clone();
        Arc::new(move |ev: AnalysisEvent| {
            let _ = app.emit(analysis::EVENT, ev);
        })
    };
    let job = Job::new(
        root.to_string_lossy().into_owned(),
        include_subfolders,
        sink,
    );
    job.set_use_ai(use_ai);
    if !manager.try_start(job.clone()) {
        return Err(AppError::coded("busy", "a sort is already running"));
    }
    let snapshot = job.snapshot();

    let opts = ScanOptions {
        include_subfolders,
        sorted_folder_names,
        excluded: scan::Exclusions::new(&s.excluded),
        ..Default::default()
    };
    tauri::async_runtime::spawn(async move {
        let Some(scan) = analysis::scan_step(&job, root, opts).await else {
            return;
        };
        let needs_ai = scan.files.iter().any(|f| f.kind.uses_ai());
        let models_dir = app.state::<AppPaths>().models_dir.clone();
        if !needs_ai || !use_ai {
            // Sort by type and never load the model: the user chose it, or
            // there are only videos, archives, … in the folder.
            return rule_only(
                &job,
                scan,
                &app,
                s.concurrency,
                use_ai,
                crate::classify::PrivacyOpts::from_settings(&s),
            )
            .await;
        }
        job.set_state(JobState::Loading, None);
        let inference = app.state::<InferenceState>();
        let loaded = tokio::select! {
            r = inference.ensure(&models_dir, &model_id) => r,
            _ = job.cancelled() => return job.set_state(JobState::Cancelled, None),
        };
        let classifier = match loaded {
            Ok(engine) => EngineClassifier { engine, model_id },
            Err(e) => {
                log::error!("model load failed: {e}");
                return job.fail("modelLoad", e.to_string());
            }
        };
        let set = super::categories::active_set(&app.state::<DbSlot>());
        let ctx = AnalyzeCtx {
            set_hash: set.ai_hash(),
            set: Arc::new(set),
            classifier: Arc::new(classifier),
            cache: app.state::<DbSlot>().0.as_ref().ok().cloned(),
            threshold: s.confidence_threshold,
            use_ai: true,
            privacy: crate::classify::PrivacyOpts::from_settings(&s),
        };
        analysis::classify_step(&job, scan, Arc::new(ctx), s.concurrency as usize).await;
    });
    Ok(snapshot)
}

/// All files are rule-based (videos, archives…): run without a model.
async fn rule_only(
    job: &Arc<Job>,
    scan: scan::ScanResult,
    app: &AppHandle,
    concurrency: u32,
    use_ai: bool,
    privacy: crate::classify::PrivacyOpts,
) {
    struct NoModel;
    impl crate::classify::Classifier for NoModel {
        fn model_id(&self) -> &str {
            "none"
        }
        async fn classify(
            &self,
            _: crate::inference::Task,
            _: crate::inference::Input,
        ) -> Result<crate::inference::Classification, crate::inference::InferenceError> {
            Err(crate::inference::InferenceError::Stopped) // never called: no AI kinds
        }
    }
    let set = super::categories::active_set(&app.state::<DbSlot>());
    let ctx = AnalyzeCtx {
        set_hash: set.ai_hash(),
        set: Arc::new(set),
        classifier: Arc::new(NoModel),
        cache: app.state::<DbSlot>().0.as_ref().ok().cloned(),
        threshold: 0.0,
        use_ai,
        privacy,
    };
    analysis::classify_step(job, scan, Arc::new(ctx), concurrency as usize).await;
}

#[tauri::command]
pub fn get_analysis(manager: State<'_, AnalysisManager>) -> Option<Snapshot> {
    manager.current().map(|j| j.snapshot())
}

#[tauri::command]
pub fn pause_analysis(manager: State<'_, AnalysisManager>, job_id: String) {
    manager.with_job(&job_id, Job::pause);
}

#[tauri::command]
pub fn resume_analysis(manager: State<'_, AnalysisManager>, job_id: String) {
    manager.with_job(&job_id, Job::resume);
}

#[tauri::command]
pub fn cancel_analysis(manager: State<'_, AnalysisManager>, job_id: String) {
    manager.with_job(&job_id, Job::cancel);
}

#[tauri::command]
pub fn clear_analysis(
    manager: State<'_, AnalysisManager>,
    moves: State<'_, crate::jobs::MoveManager>,
) {
    manager.clear();
    moves.clear();
}

#[tauri::command]
pub fn clear_classification_cache(db: State<'_, DbSlot>) -> AppResult<usize> {
    let db =
        db.0.as_ref()
            .map_err(|e| AppError::coded("database", e.clone()))?;
    Ok(db.cache_clear()?)
}
