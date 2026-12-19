//! Executes a plan with an intent log, so the database and the disk never
//! disagree, even after a crash or power loss:
//!
//! 1. one transaction: insert a chunk of `moves` rows as `pending`;
//! 2. move each file (exclusive rename; verified copy across volumes);
//! 3. one transaction: moved rows → `moved`, the rest are deleted.
//!
//! A crash between 1 and 3 leaves `pending` rows that `reconcile` resolves
//! from what's actually on disk. Category and `-duplicates` folders are
//! recorded in `batch_created_folders` BEFORE they are created, so undo can
//! always remove the ones that end up empty.

use super::fsops;
use super::planner::{NewFolder, PlannedMove};
use crate::db::history::NewMove;
use crate::db::{Db, DbError};
use serde::Serialize;
use std::collections::HashMap;
use std::io;
use std::path::Path;

pub const CHUNK: usize = 64;

/// What the analysis knew about each file (by plan item id).
#[derive(Debug, Clone)]
pub struct MoveMeta {
    pub ext: Option<String>,
    pub kind: String,
    pub size: u64,
    pub hash: String,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoveFailure {
    pub id: u32,
    pub name: String,
    /// missing | changed | destinationExists | permission | io
    pub code: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u32,
    pub total: u32,
    pub moved: u32,
    pub failed: u32,
    pub current: Option<String>,
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// (plan item id, `moves.id`)
    pub moved: Vec<(u32, i64)>,
    pub failures: Vec<MoveFailure>,
    pub cancelled: bool,
    pub folders_created: u32,
    /// False when nothing moved: the batch row was removed again.
    pub batch_kept: bool,
}

pub struct BatchSpec<'a> {
    pub id: &'a str,
    pub source_folder: &'a str,
    pub model_used: Option<&'a str>,
}

fn failure_code(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::AlreadyExists => "destinationExists",
        io::ErrorKind::NotFound => "missing",
        io::ErrorKind::PermissionDenied => "permission",
        _ => "io",
    }
}

/// Moves one file after checking it is still the one that was analyzed.
pub fn perform(m: &PlannedMove, meta: &MoveMeta) -> Result<Option<i64>, &'static str> {
    let src = std::fs::symlink_metadata(&m.from).map_err(|e| failure_code(&e))?;
    if !src.is_file() {
        return Err("missing");
    }
    if src.len() != meta.size {
        return Err("changed");
    }
    fsops::move_file(&m.from, &m.to, &meta.hash).map_err(|e| failure_code(&e))?;
    Ok(std::fs::metadata(&m.to)
        .ok()
        .and_then(|md| fsops::mtime_ms(&md)))
}

pub fn new_move(m: &PlannedMove, meta: &MoveMeta) -> NewMove {
    NewMove {
        file_name: m.final_name.clone(),
        original_file_name: m
            .from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        moved_from: m.from.to_string_lossy().into_owned(),
        moved_to: m.to.to_string_lossy().into_owned(),
        file_ext: meta.ext.clone(),
        file_kind: meta.kind.clone(),
        file_size: meta.size,
        file_hash: meta.hash.clone(),
        category: m.category.clone(),
        ai_confidence: meta.confidence,
        duplicate_action: m.action.as_str().into(),
    }
}

fn create_folders(db: &Db, batch: &str, folders: &[NewFolder]) -> Result<u32, DbError> {
    let mut n = 0;
    for f in folders {
        if f.path.is_dir() {
            continue; // appeared since planning: not ours, never removed by undo
        }
        let p = f.path.to_string_lossy();
        db.add_created_folder(batch, &p, f.kind.as_str())?;
        match std::fs::create_dir(&f.path) {
            Ok(()) => n += 1,
            Err(e) => {
                // Not created by us after all; moves into it fail individually.
                log::warn!("couldn't create {}: {e}", crate::logging::path(&f.path));
                db.remove_created_folder(batch, &p)?;
            }
        }
    }
    Ok(n)
}

/// Removes this batch's created folders that ended up empty (deepest first).
pub fn cleanup_empty_folders(db: &Db, batch: &str) -> Result<u32, DbError> {
    let mut removed = 0;
    for (path, _) in db.created_folders(batch)? {
        let p = Path::new(&path);
        if !p.exists() {
            db.remove_created_folder(batch, &path)?;
        } else if fsops::remove_dir_if_empty(p) {
            db.remove_created_folder(batch, &path)?;
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn run_batch(
    db: &Db,
    spec: BatchSpec<'_>,
    moves: &[PlannedMove],
    folders: &[NewFolder],
    meta: &HashMap<u32, MoveMeta>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Progress),
) -> Result<Outcome, DbError> {
    db.create_batch(spec.id, spec.source_folder, spec.model_used)?;
    let mut out = Outcome {
        folders_created: create_folders(db, spec.id, folders)?,
        ..Default::default()
    };
    let mut p = Progress {
        total: moves.len() as u32,
        ..Default::default()
    };
    progress(&p);

    for chunk in moves.chunks(CHUNK) {
        if cancelled() {
            out.cancelled = true;
            break;
        }
        let rows: Vec<NewMove> = chunk.iter().map(|m| new_move(m, &meta[&m.id])).collect();
        let ids = db.insert_pending(spec.id, &rows)?; // step 1
        let mut ok = Vec::with_capacity(chunk.len());
        let mut failed = Vec::new();
        for (m, row_id) in chunk.iter().zip(&ids) {
            if cancelled() {
                out.cancelled = true;
                failed.push(*row_id); // never attempted
                continue;
            }
            p.current = Some(m.final_name.clone());
            match perform(m, &meta[&m.id]) {
                // step 2
                Ok(mtime) => {
                    ok.push((*row_id, mtime));
                    out.moved.push((m.id, *row_id));
                    p.moved += 1;
                }
                Err(code) => {
                    failed.push(*row_id);
                    out.failures.push(MoveFailure {
                        id: m.id,
                        name: m.final_name.clone(),
                        code: code.into(),
                    });
                    p.failed += 1;
                }
            }
            p.done += 1;
            if p.done.is_multiple_of(16) {
                progress(&p);
            }
        }
        db.commit_chunk(&ok, &failed)?; // step 3
        progress(&p);
    }

    p.current = None;
    progress(&p);
    cleanup_empty_folders(db, spec.id)?;
    if out.moved.is_empty() {
        db.delete_batch(spec.id)?;
    } else {
        out.batch_kept = true;
        db.finish_batch(
            spec.id,
            if out.cancelled {
                "cancelled"
            } else {
                "completed"
            },
        )?;
    }
    Ok(out)
}

#[cfg(test)]
pub mod tests_support {
    use super::*;
    use crate::core::planner::{self, PlanInput, PlanItem, RealFs, Resolution};

    pub fn setup(
        files: &[(&str, &str)],
    ) -> (tempfile::TempDir, Vec<PlanItem>, HashMap<u32, MoveMeta>) {
        let d = tempfile::tempdir().unwrap();
        let mut items = vec![];
        let mut meta = HashMap::new();
        for (i, (rel, content)) in files.iter().enumerate() {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, content).unwrap();
            let hash = crate::scan::hash_file(&p).unwrap();
            items.push(PlanItem {
                id: i as u32,
                from: p.clone(),
                name: p.file_name().unwrap().to_string_lossy().into(),
                category: "photos".into(),
                hash: hash.clone(),
                size: content.len() as u64,
            });
            meta.insert(
                i as u32,
                MoveMeta {
                    ext: Some("jpg".into()),
                    kind: "image".into(),
                    size: content.len() as u64,
                    hash,
                    confidence: Some(0.9),
                },
            );
        }
        (d, items, meta)
    }

    pub fn make_plan(
        root: &Path,
        items: Vec<PlanItem>,
        default: Option<Resolution>,
    ) -> planner::Plan {
        let names: HashMap<String, String> = [("photos".to_string(), "Photos".to_string())].into();
        planner::plan(
            PlanInput {
                root,
                items,
                folder_names: &names,
                resolutions: &HashMap::new(),
                default_resolution: default,
            },
            &RealFs,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::*;
    use super::*;
    use crate::core::planner::{DuplicateAction, Resolution};
    use std::cell::Cell;

    fn spec(root: &Path) -> (String, String) {
        ("batch-1".into(), root.to_string_lossy().into())
    }

    #[test]
    fn moves_files_records_rows_and_folders() {
        let (d, items, meta) = setup(&[("a.jpg", "A"), ("sub/a.jpg", "A2"), ("b.jpg", "B")]);
        let plan = make_plan(d.path(), items, Some(Resolution::DuplicatesFolder));
        assert_eq!(plan.unresolved, 0);
        let db = Db::open_in_memory().unwrap();
        let (id, src) = spec(d.path());
        let mut events = 0;
        let out = run_batch(
            &db,
            BatchSpec {
                id: &id,
                source_folder: &src,
                model_used: Some("m"),
            },
            &plan.moves,
            &plan.folders,
            &meta,
            &|| false,
            &mut |_| events += 1,
        )
        .unwrap();
        assert!(out.failures.is_empty() && out.batch_kept && events > 0);
        assert_eq!(out.moved.len(), 3);
        let root = d.path();
        assert_eq!(
            std::fs::read_to_string(root.join("Photos/a.jpg")).unwrap(),
            "A"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("Photos/a-duplicates/a.jpg")).unwrap(),
            "A2"
        );
        assert!(root.join("Photos/b.jpg").exists() && !root.join("a.jpg").exists());
        let rows = db.moves_with_status("moved").unwrap();
        assert_eq!(rows.len(), 3);
        let dup = rows
            .iter()
            .find(|r| r.moved_to.contains("a-duplicates"))
            .unwrap();
        assert_eq!(
            dup.duplicate_action,
            DuplicateAction::DuplicatesFolder.as_str()
        );
        assert!(dup.file_mtime_ms.is_some());
        let folders = db.created_folders(&id).unwrap();
        assert_eq!(folders.len(), 2, "{folders:?}"); // Photos + a-duplicates
        assert_eq!(db.batch_summary(&id).unwrap().unwrap().status, "completed");
    }

    #[test]
    fn changed_or_missing_files_fail_individually_never_overwrite() {
        let (d, items, meta) = setup(&[("a.jpg", "A"), ("b.jpg", "B"), ("c.jpg", "C")]);
        let plan = make_plan(d.path(), items, None);
        std::fs::write(d.path().join("a.jpg"), "changed!").unwrap();
        std::fs::remove_file(d.path().join("b.jpg")).unwrap();
        // c's target appears after planning.
        std::fs::create_dir(d.path().join("Photos")).unwrap();
        std::fs::write(d.path().join("Photos/c.jpg"), "someone else").unwrap();
        let db = Db::open_in_memory().unwrap();
        let (id, src) = spec(d.path());
        let out = run_batch(
            &db,
            BatchSpec {
                id: &id,
                source_folder: &src,
                model_used: None,
            },
            &plan.moves,
            &plan.folders,
            &meta,
            &|| false,
            &mut |_| {},
        )
        .unwrap();
        let codes: Vec<_> = out.failures.iter().map(|f| f.code.as_str()).collect();
        assert_eq!(codes, vec!["changed", "missing", "destinationExists"]);
        assert_eq!(
            std::fs::read_to_string(d.path().join("Photos/c.jpg")).unwrap(),
            "someone else"
        );
        assert!(d.path().join("c.jpg").exists());
        assert!(!out.batch_kept, "nothing moved: no batch");
        assert!(db.all_moves().unwrap().is_empty());
        assert!(d.path().join("Photos").exists(), "the folder wasn't ours");
    }

    #[test]
    fn cancel_stops_between_files_and_cleans_unused_folders() {
        let files: Vec<(String, String)> = (0..100)
            .map(|i| (format!("f{i:03}.jpg"), format!("{i}")))
            .collect();
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let (d, items, meta) = setup(&refs);
        let plan = make_plan(d.path(), items, None);
        let db = Db::open_in_memory().unwrap();
        let (id, src) = spec(d.path());
        let n = Cell::new(0);
        let out = run_batch(
            &db,
            BatchSpec {
                id: &id,
                source_folder: &src,
                model_used: None,
            },
            &plan.moves,
            &plan.folders,
            &meta,
            &|| {
                n.set(n.get() + 1);
                n.get() > 10
            },
            &mut |_| {},
        )
        .unwrap();
        assert!(out.cancelled);
        assert!(!out.moved.is_empty() && out.moved.len() < 100);
        assert_eq!(
            db.moves_with_status("moved").unwrap().len(),
            out.moved.len()
        );
        assert!(
            db.moves_with_status("pending").unwrap().is_empty(),
            "no leftovers"
        );
        assert_eq!(db.batch_summary(&id).unwrap().unwrap().status, "cancelled");
        let left = std::fs::read_dir(d.path())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_file())
            .count();
        assert_eq!(left + out.moved.len(), 100);
    }

    #[test]
    fn empty_created_folder_is_removed_when_all_moves_fail() {
        let (d, items, meta) = setup(&[("a.jpg", "A")]);
        let plan = make_plan(d.path(), items, None);
        std::fs::remove_file(d.path().join("a.jpg")).unwrap();
        let db = Db::open_in_memory().unwrap();
        let (id, src) = spec(d.path());
        run_batch(
            &db,
            BatchSpec {
                id: &id,
                source_folder: &src,
                model_used: None,
            },
            &plan.moves,
            &plan.folders,
            &meta,
            &|| false,
            &mut |_| {},
        )
        .unwrap();
        assert!(!d.path().join("Photos").exists());
    }
}
