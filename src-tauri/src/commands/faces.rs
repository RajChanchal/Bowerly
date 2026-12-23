//! People in the Showcase: the face models, the face index job, and people.
//!
//! Finding faces is opt-in: nothing runs until the user downloads the face
//! models and asks to find people in a folder.

use super::moves::db_of;
use super::sort::DbSlot;
use crate::db::Db;
use crate::db::faces::{FileRow, NewFace, PersonView};
use crate::download::DownloadManager;
use crate::error::{AppError, AppResult};
use crate::faces::engine::{Engine, MIN_FACE_PX};
use crate::faces::{self, PACK_ID};
use crate::models::{self, InstallState};
use crate::paths::AppPaths;
use crate::scan::ScannedFile;
use crate::showcase::{browse, thumbs};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use tauri::{AppHandle, Emitter, Manager, State};

pub const EVENT: &str = "faces";
/// Faces are looked for in a copy of the photo this big (long edge).
const ANALYSE_PX: u32 = 1600;

#[derive(Default)]
pub struct FaceState {
    engine: Mutex<Option<Arc<Engine>>>,
    job: Mutex<Option<Arc<FaceJob>>>,
}

impl FaceState {
    fn current(&self) -> Option<Arc<FaceJob>> {
        self.job.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The loaded models (loaded once, on first use).
    fn engine(&self, models_root: &Path) -> AppResult<Arc<Engine>> {
        let mut slot = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = slot.as_ref() {
            return Ok(e.clone());
        }
        let pack = faces::pack();
        if models::install_state(models_root, &pack) != InstallState::Installed {
            return Err(AppError::coded(
                "noFacePack",
                "the face models aren't downloaded",
            ));
        }
        let dir = models::model_dir(models_root, PACK_ID);
        let file = |role| dir.join(&pack.file(role).expect("pack lists both files").file_name);
        let engine = Engine::load(&file("detector"), &file("recognizer"))
            .map(Arc::new)
            .map_err(|e| AppError::coded("modelLoad", e.to_string()))?;
        *slot = Some(engine.clone());
        Ok(engine)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FaceJobState {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceSnapshot {
    pub job_id: String,
    pub folder: String,
    pub include_subfolders: bool,
    pub state: FaceJobState,
    /// Photos in the folder.
    pub total: u32,
    /// Photos done (including ones already analysed before).
    pub done: u32,
    /// Faces found in this run.
    pub faces: u32,
    pub error: Option<String>,
}

pub struct FaceJob {
    id: String,
    cancel: AtomicBool,
    snap: Mutex<FaceSnapshot>,
    app: AppHandle,
}

impl FaceJob {
    fn snapshot(&self) -> FaceSnapshot {
        self.snap.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn update(&self, f: impl FnOnce(&mut FaceSnapshot)) {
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FacePackStatus {
    pub install: InstallState,
    pub total_size: u64,
}

#[tauri::command]
pub fn face_pack_status(paths: State<'_, AppPaths>) -> FacePackStatus {
    let pack = faces::pack();
    FacePackStatus {
        install: models::install_state(&paths.models_dir, &pack),
        total_size: pack.total_size(),
    }
}

/// Downloads the face models (progress arrives as `model-download` events).
#[tauri::command]
pub fn download_face_pack(app: AppHandle, mgr: State<'_, Arc<DownloadManager>>) -> AppResult<()> {
    let sink = Arc::new(move |p| {
        let _ = app.emit(super::setup::DOWNLOAD_EVENT, p);
    });
    mgr.start(faces::pack(), sink)
}

#[tauri::command]
pub fn cancel_face_pack(mgr: State<'_, Arc<DownloadManager>>) -> AppResult<()> {
    mgr.cancel(PACK_ID)
}

/// What one worker found in one photo.
struct Analysed {
    file: ScannedFile,
    result: Result<(u32, u32, Vec<NewFace>), String>,
}

fn analyse(engine: &Engine, file: &ScannedFile) -> Result<(u32, u32, Vec<NewFace>), String> {
    let img = thumbs::render(&file.path, ANALYSE_PX)
        .map_err(|e| e.to_string())?
        .ok_or("no decoder for this file")?
        .to_rgb8();
    let mut out = vec![];
    for face in engine.detect(&img).map_err(|e| e.to_string())? {
        if face.bbox[2] < MIN_FACE_PX {
            continue;
        }
        let print = engine.faceprint(&img, &face).map_err(|e| e.to_string())?;
        out.push(NewFace {
            bbox: face.bbox,
            score: face.score,
            print,
        });
    }
    Ok((img.width(), img.height(), out))
}

/// Photos that still need analysing. Unchanged ones are skipped, and moved
/// ones (same name, size and time; old path gone) keep their faces.
fn todo(db: &Db, files: Vec<ScannedFile>) -> Result<Vec<ScannedFile>, crate::db::DbError> {
    let mut out = vec![];
    for f in files {
        if db.face_file_fresh(&f.path_text, f.size, f.modified_ms)? {
            continue;
        }
        let moved_from = db
            .face_file_twins(&f.name, f.size, f.modified_ms)?
            .into_iter()
            .find(|old| !Path::new(old).exists());
        match moved_from {
            Some(old) => db.relink_face_file(&old, &f.path_text)?,
            None => out.push(f),
        }
    }
    Ok(out)
}

fn run(
    job: &FaceJob,
    db: &Db,
    engine: Arc<Engine>,
    photos: Vec<ScannedFile>,
) -> Result<(), String> {
    let total = photos.len();
    let pending = todo(db, photos).map_err(|e| e.to_string())?;
    job.update(|s| s.done = (total - pending.len()) as u32);
    let mut people = db.load_people().map_err(|e| e.to_string())?;

    let workers = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(1, 4))
        .unwrap_or(2);
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<Analysed>(workers * 2);
    let mut last = std::time::Instant::now();
    std::thread::scope(|s| -> Result<(), String> {
        for _ in 0..workers {
            let tx = tx.clone();
            let (engine, next, pending) = (engine.clone(), &next, &pending);
            s.spawn(move || {
                loop {
                    if job.cancelled() {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(file) = pending.get(i) else { break };
                    let result = analyse(&engine, file);
                    if tx
                        .send(Analysed {
                            file: file.clone(),
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for a in rx {
            let (w, h, found) = match a.result {
                Ok(r) => r,
                Err(e) => {
                    log::debug!(
                        "faces: skipped {}: {e}",
                        crate::logging::path(&a.file.path_text)
                    );
                    (0, 0, vec![]) // recorded as "no faces" so it isn't retried every time
                }
            };
            db.record_faces(
                &FileRow {
                    path: &a.file.path_text,
                    name: &a.file.name,
                    size: a.file.size,
                    mtime_ms: a.file.modified_ms,
                    width: w,
                    height: h,
                },
                &found,
                &mut people,
            )
            .map_err(|e| e.to_string())?;
            let n = found.len() as u32;
            let now = std::time::Instant::now();
            let emit = now.duration_since(last).as_millis() >= 150;
            if emit {
                last = now;
                job.update(|s| {
                    s.done += 1;
                    s.faces += n;
                });
            } else {
                let mut s = job.snap.lock().unwrap_or_else(|e| e.into_inner());
                s.done += 1;
                s.faces += n;
            }
        }
        Ok(())
    })
}

/// Finds faces in the photos of `folder` (only new or changed photos are analysed).
#[tauri::command]
pub async fn start_face_index(
    app: AppHandle,
    state: State<'_, FaceState>,
    db: State<'_, DbSlot>,
    paths: State<'_, AppPaths>,
    folder: String,
    include_subfolders: bool,
) -> AppResult<FaceSnapshot> {
    if state
        .current()
        .is_some_and(|j| j.snapshot().state == FaceJobState::Running)
    {
        return Err(AppError::coded("busy", "already finding people"));
    }
    let db = db_of(&db)?;
    let models_root = paths.models_dir.clone();
    let home = crate::access::real_home();
    let data = paths.data_dir.clone();
    let listing = tauri::async_runtime::spawn_blocking(move || {
        browse::list_folder(
            Path::new(&folder),
            include_subfolders,
            home.as_deref(),
            &data,
        )
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
    .map_err(|e| AppError::coded(e.code(), e.to_string()))?;
    let photos: Vec<ScannedFile> = listing
        .files
        .into_iter()
        .filter(|f| f.kind == crate::classify::kind::FileKind::Image)
        .collect();

    let job = Arc::new(FaceJob {
        id: uuid::Uuid::new_v4().to_string(),
        cancel: AtomicBool::new(false),
        snap: Mutex::new(FaceSnapshot {
            job_id: String::new(),
            folder: listing.root,
            include_subfolders,
            state: FaceJobState::Running,
            total: photos.len() as u32,
            done: 0,
            faces: 0,
            error: None,
        }),
        app: app.clone(),
    });
    job.snap.lock().unwrap_or_else(|e| e.into_inner()).job_id = job.id.clone();
    *state.job.lock().unwrap_or_else(|e| e.into_inner()) = Some(job.clone());
    let first = job.snapshot();

    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<FaceState>();
        let result = state
            .engine(&models_root)
            .map_err(|e| e.to_string())
            .and_then(|engine| run(&job, &db, engine, photos));
        job.update(|s| match result {
            Ok(()) if job.cancelled() => s.state = FaceJobState::Cancelled,
            Ok(()) => {
                s.state = FaceJobState::Completed;
                s.done = s.total;
            }
            Err(e) => {
                log::error!("finding faces failed: {e}");
                s.state = FaceJobState::Failed;
                s.error = Some(e);
            }
        });
    });
    Ok(first)
}

#[tauri::command]
pub fn get_face_index(state: State<'_, FaceState>) -> Option<FaceSnapshot> {
    state.current().map(|j| j.snapshot())
}

#[tauri::command]
pub fn cancel_face_index(state: State<'_, FaceState>, job_id: String) {
    if let Some(j) = state.current().filter(|j| j.id == job_id) {
        j.cancel.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn list_people(db: State<'_, DbSlot>, folder: String) -> AppResult<Vec<PersonView>> {
    let db = db_of(&db)?;
    tauri::async_runtime::spawn_blocking(move || Ok(db.people_in(&folder)?))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
}

/// A small square picture of one face (for the person's avatar), cached.
#[tauri::command]
pub async fn face_crop(
    db: State<'_, DbSlot>,
    paths: State<'_, AppPaths>,
    face_id: i64,
) -> AppResult<Option<String>> {
    let db = db_of(&db)?;
    let out = paths.thumbs_dir.join(format!("face-{face_id}.jpg"));
    tauri::async_runtime::spawn_blocking(move || {
        if out.is_file() {
            return Ok(Some(out.to_string_lossy().into_owned()));
        }
        let Some(b) = db.face_box(face_id)? else {
            return Ok(None);
        };
        let Some(img) = thumbs::render(Path::new(&b.path), ANALYSE_PX)
            .ok()
            .flatten()
        else {
            return Ok(None);
        };
        // Boxes were measured on a copy `b.width` wide; scale to this one.
        let k = if b.width > 0 {
            img.width() as f32 / b.width as f32
        } else {
            1.0
        };
        let [x, y, w, h] = b.bbox.map(|v| v * k);
        let side = w.max(h) * 1.4;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let x0 = (cx - side / 2.0).clamp(0.0, img.width() as f32 - 1.0) as u32;
        let y0 = (cy - side / 2.0).clamp(0.0, img.height() as f32 - 1.0) as u32;
        let s = (side as u32)
            .min(img.width() - x0)
            .min(img.height() - y0)
            .max(1);
        let face = img.crop_imm(x0, y0, s, s).thumbnail(160, 160).to_rgb8();
        let tmp: PathBuf = out.with_extension("tmp");
        face.save_with_format(&tmp, image::ImageFormat::Jpeg)
            .map_err(|e| AppError::Invalid(e.to_string()))?;
        std::fs::rename(&tmp, &out)?;
        Ok(Some(out.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}

#[tauri::command]
pub async fn rename_person(
    db: State<'_, DbSlot>,
    person_id: i64,
    name: Option<String>,
) -> AppResult<()> {
    let db = db_of(&db)?;
    let name = name
        .map(|n| n.trim().chars().take(80).collect::<String>())
        .filter(|n| !n.is_empty());
    tauri::async_runtime::spawn_blocking(move || {
        if db.rename_person(person_id, name.as_deref())? {
            Ok(())
        } else {
            Err(AppError::coded("notFound", "no such person"))
        }
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}

#[tauri::command]
pub async fn merge_people(db: State<'_, DbSlot>, into: i64, from: i64) -> AppResult<()> {
    let db = db_of(&db)?;
    tauri::async_runtime::spawn_blocking(move || Ok(db.merge_people(into, from)?))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
}

/// "Not this person" for the given photos. Returns how many faces were taken away.
#[tauri::command]
pub async fn remove_from_person(
    db: State<'_, DbSlot>,
    person: i64,
    paths: Vec<String>,
) -> AppResult<u32> {
    let db = db_of(&db)?;
    tauri::async_runtime::spawn_blocking(move || Ok(db.remove_from_person(person, &paths)?))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
}

/// Deletes all face data (faceprints, people, face pictures). Photos are untouched.
#[tauri::command]
pub async fn delete_face_data(
    state: State<'_, FaceState>,
    db: State<'_, DbSlot>,
    paths: State<'_, AppPaths>,
) -> AppResult<usize> {
    if state
        .current()
        .is_some_and(|j| j.snapshot().state == FaceJobState::Running)
    {
        return Err(AppError::coded("busy", "people are being found right now"));
    }
    let db = db_of(&db)?;
    let thumbs_dir = paths.thumbs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let n = db.delete_face_data()?;
        if let Ok(rd) = std::fs::read_dir(&thumbs_dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("face-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(n)
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}
