//! Move commands: plan (dry run with conflicts) → start → progress → result.
//!
//! The UI never sends paths: files come from the finished analysis job, and
//! only their categories (overrides), folder display names and duplicate
//! choices come from the UI. Folder names are sanitized by the planner.

use super::sort::DbSlot;
use crate::classify::categories::{CategorySet, NEEDS_REVIEW};
use crate::core::mover::{self, BatchSpec, MoveMeta, Progress};
use crate::core::planner::{self, KEEP_IN_PLACE, Plan, PlanInput, PlanItem, RealFs, Resolution};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::jobs::AnalysisManager;
use crate::jobs::analysis::{JobError, JobState};
use crate::jobs::moving::{self, FsLock, MoveJob, MoveManager, MoveSnapshot, MoveState};
use crate::settings::SettingsStore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveRequest {
    pub job_id: String,
    #[serde(default)]
    pub overrides: HashMap<u32, String>,
    #[serde(default)]
    pub folder_names: HashMap<String, String>,
    #[serde(default)]
    pub resolutions: HashMap<u32, Resolution>,
    /// "Apply to all remaining conflicts"; else the Settings default.
    pub default_resolution: Option<Resolution>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSummary {
    pub moves: u32,
    pub unchanged: u32,
    pub kept: u32,
    pub blocked: u32,
    pub new_folders: u32,
    pub conflicts: Vec<planner::Conflict>,
    pub unresolved: u32,
}

pub(crate) fn db_of(slot: &DbSlot) -> AppResult<Arc<Db>> {
    slot.0.clone().map_err(|e| AppError::coded("database", e))
}

fn settings_default(settings: &SettingsStore) -> Option<Resolution> {
    match settings.get().duplicate_default.as_str() {
        "duplicatesFolder" => Some(Resolution::DuplicatesFolder),
        "rename" => Some(Resolution::Rename),
        _ => None,
    }
}

struct Built {
    plan: Plan,
    meta: HashMap<u32, MoveMeta>,
    folder: String,
    model_id: Option<String>,
}

fn build(
    analysis: &AnalysisManager,
    set: &CategorySet,
    req: MoveRequest,
    fallback: Option<Resolution>,
) -> AppResult<Built> {
    let job = analysis
        .current()
        .filter(|j| j.id == req.job_id)
        .ok_or_else(|| AppError::coded("noPlan", "that analysis is no longer available"))?;
    let snap = job.snapshot();
    if !matches!(snap.state, JobState::Completed | JobState::Cancelled) {
        return Err(AppError::coded("busy", "the analysis hasn't finished"));
    }
    let valid = |c: &str| c == KEEP_IN_PLACE || set.ids().any(|i| i == c);
    let mut items = Vec::with_capacity(snap.items.len());
    let mut meta = HashMap::with_capacity(snap.items.len());
    for it in &snap.items {
        let category = req
            .overrides
            .get(&it.id)
            .cloned()
            .unwrap_or_else(|| it.category.clone());
        if !valid(&category) {
            // Deleted on the Categories page after the analysis.
            return Err(AppError::coded(
                "categoryGone",
                format!("unknown category {category}"),
            ));
        }
        items.push(PlanItem {
            id: it.id,
            from: PathBuf::from(&it.path),
            name: it.name.clone(),
            category,
            hash: it.hash.clone(),
            size: it.size,
        });
        meta.insert(
            it.id,
            MoveMeta {
                ext: it.ext.clone(),
                kind: it.kind.as_str().into(),
                size: it.size,
                hash: it.hash.clone(),
                confidence: it.confidence,
            },
        );
    }
    let mut names = req.folder_names;
    names
        .entry(NEEDS_REVIEW.into())
        .or_insert_with(|| "Needs Review".into());
    let root = PathBuf::from(&snap.folder);
    let plan = planner::plan(
        PlanInput {
            root: &root,
            items,
            folder_names: &names,
            resolutions: &req.resolutions,
            default_resolution: req.default_resolution.or(fallback),
        },
        &RealFs,
    );
    Ok(Built {
        plan,
        meta,
        folder: snap.folder,
        model_id: snap.model_id.filter(|m| m != "none"),
    })
}

fn summary(p: &Plan) -> PlanSummary {
    PlanSummary {
        moves: p.moves.len() as u32,
        unchanged: p.unchanged.len() as u32,
        kept: p.kept.len() as u32,
        blocked: p.blocked.len() as u32,
        new_folders: p.folders.len() as u32,
        conflicts: p.conflicts.clone(),
        unresolved: p.unresolved as u32,
    }
}

/// The dry run: final paths and conflicts, with the given choices applied.
#[tauri::command]
pub async fn plan_moves(app: AppHandle, request: MoveRequest) -> AppResult<PlanSummary> {
    use tauri::Manager;
    let fallback = settings_default(&app.state::<SettingsStore>());
    tauri::async_runtime::spawn_blocking(move || {
        let set = super::categories::active_set(&app.state::<DbSlot>());
        let built = build(&app.state::<AnalysisManager>(), &set, request, fallback)?;
        Ok(summary(&built.plan))
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}

#[tauri::command]
pub async fn start_moves(
    app: AppHandle,
    db: State<'_, DbSlot>,
    lock: State<'_, FsLock>,
    moves: State<'_, MoveManager>,
    settings: State<'_, SettingsStore>,
    request: MoveRequest,
) -> AppResult<MoveSnapshot> {
    use tauri::Manager;
    let db = db_of(&db)?;
    let guard = lock
        .try_acquire()
        .ok_or_else(|| AppError::coded("busy", "files are already being moved or restored"))?;
    let fallback = settings_default(&settings);
    let analysis_job_id = request.job_id.clone();
    let built = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let set = super::categories::active_set(&app.state::<DbSlot>());
            build(&app.state::<AnalysisManager>(), &set, request, fallback)
        })
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))??
    };
    if built.plan.unresolved > 0 {
        return Err(AppError::coded(
            "unresolvedConflicts",
            "some conflicts have no choice yet",
        ));
    }
    if built.plan.moves.is_empty() {
        return Err(AppError::coded("nothingToMove", "there is nothing to move"));
    }

    let snap = MoveSnapshot {
        job_id: uuid::Uuid::new_v4().to_string(),
        analysis_job_id,
        folder: built.folder.clone(),
        state: MoveState::Running,
        error: None,
        progress: Progress {
            total: built.plan.moves.len() as u32,
            ..Default::default()
        },
        failures: vec![],
        unchanged: built.plan.unchanged.len() as u32,
        kept: built.plan.kept.len() as u32,
        blocked: built.plan.blocked.len() as u32,
        folders_created: 0,
        by_category: BTreeMap::new(),
        in_history: false,
    };
    let sink: moving::Sink = {
        let app = app.clone();
        Arc::new(move |s: &MoveSnapshot| {
            let _ = app.emit(moving::EVENT, s);
        })
    };
    let job = MoveJob::new(snap, sink);
    moves.set(job.clone());
    let first = job.snapshot();

    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard; // released when the batch is done
        let Built {
            plan,
            meta,
            folder,
            model_id,
        } = built;
        let mut last = std::time::Instant::now();
        let result = mover::run_batch(
            &db,
            BatchSpec {
                id: &job.id,
                source_folder: &folder,
                model_used: model_id.as_deref(),
            },
            &plan.moves,
            &plan.folders,
            &meta,
            &|| job.is_cancelled(),
            &mut |p| {
                // ~10 updates/s is plenty for the UI.
                if last.elapsed().as_millis() >= 100 || p.done == p.total {
                    last = std::time::Instant::now();
                    job.update(|s| s.progress = p.clone());
                }
            },
        );
        match result {
            Ok(out) => {
                let category: HashMap<u32, &str> = plan
                    .moves
                    .iter()
                    .map(|m| (m.id, m.category.as_str()))
                    .collect();
                let mut by_category = BTreeMap::new();
                for (id, _) in &out.moved {
                    *by_category.entry(category[id].to_string()).or_insert(0) += 1;
                }
                log::info!(
                    "batch {}: moved {}, failed {}, cancelled {}",
                    job.id,
                    out.moved.len(),
                    out.failures.len(),
                    out.cancelled
                );
                job.update(|s| {
                    s.progress.current = None;
                    s.progress.moved = out.moved.len() as u32;
                    s.progress.failed = out.failures.len() as u32;
                    s.failures = out.failures;
                    s.folders_created = out.folders_created;
                    s.by_category = by_category;
                    s.in_history = out.batch_kept;
                    s.state = if out.cancelled {
                        MoveState::Cancelled
                    } else {
                        MoveState::Completed
                    };
                });
            }
            Err(e) => {
                log::error!("batch {} failed: {e}", job.id);
                job.update(|s| {
                    s.state = MoveState::Failed;
                    s.error = Some(JobError {
                        code: "database".into(),
                        message: e.to_string(),
                    });
                });
            }
        }
    });
    Ok(first)
}

#[tauri::command]
pub fn get_move_job(moves: State<'_, MoveManager>) -> Option<MoveSnapshot> {
    moves.current().map(|j| j.snapshot())
}

#[tauri::command]
pub fn cancel_moves(moves: State<'_, MoveManager>, job_id: String) {
    if let Some(j) = moves.current().filter(|j| j.id == job_id) {
        j.cancel();
    }
}

#[tauri::command]
pub fn clear_move_job(moves: State<'_, MoveManager>) {
    moves.clear();
}
