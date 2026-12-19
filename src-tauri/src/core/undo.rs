//! Undo: puts files back where they came from, using the move history.
//!
//! Pre-flight checks every file first:
//! - `Missing`:  it is no longer at `moved_to` (deleted or moved by the user)
//! - `Changed`:  it was edited since the sort (size, or mtime + hash, differ)
//! - `Occupied`: something else now sits at `moved_from`
//!
//! Files with an issue are only restored if the user chose to:
//! `Force` restores a changed file anyway, `Rename` restores next to an
//! occupied path as `<stem>-NN.<ext>`. NOTHING is ever overwritten: an
//! occupied original path always gets a new name, whatever the choice.
//! Restores use the same intent log as moves (`undoing` → `undone`).

use super::{fsops, mover, naming};
use crate::db::history::MoveRow;
use crate::db::{Db, DbError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    Missing,
    Changed,
    Occupied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UndoChoice {
    Skip,
    /// Restore under a new name next to the occupied original path.
    Rename,
    /// Restore even though the file changed (still never overwrites).
    Force,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoIssue {
    pub move_id: i64,
    pub file_name: String,
    pub moved_from: String,
    pub moved_to: String,
    pub kinds: Vec<IssueKind>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoPreview {
    /// Files that can be restored (status `moved`).
    pub total: u32,
    pub issues: Vec<UndoIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoFailure {
    pub move_id: i64,
    pub file_name: String,
    pub code: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub restored: u32,
    /// Restored under a new name because the original path was taken.
    pub renamed: u32,
    pub skipped: u32,
    pub missing: u32,
    pub failed: Vec<UndoFailure>,
    pub folders_removed: u32,
}

fn is_present(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

pub fn check(row: &MoveRow) -> Vec<IssueKind> {
    let to = Path::new(&row.moved_to);
    let Ok(meta) = std::fs::symlink_metadata(to) else {
        return vec![IssueKind::Missing];
    };
    if !meta.is_file() {
        return vec![IssueKind::Missing];
    }
    let mut kinds = vec![];
    let same_mtime = row.file_mtime_ms.is_some() && fsops::mtime_ms(&meta) == row.file_mtime_ms;
    let changed = meta.len() != row.file_size
        || (!same_mtime && crate::scan::hash_file(to).map_or(true, |h| h != row.file_hash));
    if changed {
        kinds.push(IssueKind::Changed);
    }
    if is_present(Path::new(&row.moved_from)) {
        kinds.push(IssueKind::Occupied);
    }
    kinds
}

pub fn preflight(rows: &[MoveRow]) -> UndoPreview {
    UndoPreview {
        total: rows.len() as u32,
        issues: rows
            .iter()
            .filter_map(|r| {
                let kinds = check(r);
                (!kinds.is_empty()).then(|| UndoIssue {
                    move_id: r.id,
                    file_name: r.file_name.clone(),
                    moved_from: r.moved_from.clone(),
                    moved_to: r.moved_to.clone(),
                    kinds,
                })
            })
            .collect(),
    }
}

/// First free `<stem>-NN.<ext>` next to `original`.
fn free_name(original: &Path, reserved: &HashSet<String>) -> PathBuf {
    let dir = original.parent().unwrap_or(Path::new(""));
    let name = original
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    (1u32..)
        .map(|n| dir.join(naming::numbered(&name, n)))
        .find(|p| !is_present(p) && !reserved.contains(&naming::key(&p.to_string_lossy())))
        .expect("some number is free")
}

pub fn execute(
    db: &Db,
    rows: &[MoveRow],
    choices: &HashMap<i64, UndoChoice>,
    progress: &mut dyn FnMut(u32, u32),
) -> Result<UndoResult, DbError> {
    let mut res = UndoResult::default();
    let mut batches = BTreeSet::new();
    let total = rows.len() as u32;
    let mut done = 0;
    // Restore targets taken within this run (two rows can share a name).
    let mut reserved: HashSet<String> = HashSet::new();

    for chunk in rows.chunks(mover::CHUNK) {
        let mut planned: Vec<(&MoveRow, PathBuf, bool)> = vec![];
        let mut missing = vec![];
        for row in chunk {
            batches.insert(row.batch_id.clone());
            let kinds = check(row);
            if kinds.contains(&IssueKind::Missing) {
                missing.push(row.id);
                res.missing += 1;
                continue;
            }
            let choice = choices.get(&row.id).copied();
            if !kinds.is_empty() && !matches!(choice, Some(UndoChoice::Rename | UndoChoice::Force))
            {
                res.skipped += 1;
                continue;
            }
            if choice == Some(UndoChoice::Skip) {
                res.skipped += 1;
                continue;
            }
            let from = PathBuf::from(&row.moved_from);
            let taken = kinds.contains(&IssueKind::Occupied)
                || reserved.contains(&naming::key(&row.moved_from));
            let target = if taken {
                free_name(&from, &reserved)
            } else {
                from
            };
            reserved.insert(naming::key(&target.to_string_lossy()));
            planned.push((row, target, kinds.contains(&IssueKind::Changed)));
        }

        let intents: Vec<(i64, String)> = planned
            .iter()
            .map(|(r, t, _)| (r.id, t.to_string_lossy().into_owned()))
            .collect();
        db.begin_undo(&intents)?;
        let (mut ok, mut back) = (vec![], vec![]);
        for (row, target, changed) in &planned {
            let src = Path::new(&row.moved_to);
            let hash = if *changed {
                crate::scan::hash_file(src).unwrap_or_default()
            } else {
                row.file_hash.clone()
            };
            let r = target
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| fsops::move_file(src, target, &hash));
            match r {
                Ok(()) => {
                    ok.push(row.id);
                    res.restored += 1;
                    if target != Path::new(&row.moved_from) {
                        res.renamed += 1;
                    }
                }
                Err(e) => {
                    log::warn!(
                        "undo of {} failed: {e}",
                        crate::logging::path(&row.moved_to)
                    );
                    back.push(row.id);
                    res.failed.push(UndoFailure {
                        move_id: row.id,
                        file_name: row.file_name.clone(),
                        code: match e.kind() {
                            std::io::ErrorKind::PermissionDenied => "permission",
                            std::io::ErrorKind::AlreadyExists => "destinationExists",
                            _ => "io",
                        }
                        .into(),
                    });
                }
            }
        }
        db.finish_undo(&ok, &back, &missing)?;
        done += chunk.len() as u32;
        progress(done, total);
    }

    for b in &batches {
        res.folders_removed += mover::cleanup_empty_folders(db, b)?;
        db.recompute_batch_status(b)?;
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mover::{BatchSpec, run_batch, tests_support};
    use crate::core::planner::Resolution;

    /// Sorts a, sub/a (→ duplicates folder) and b; returns the open db.
    fn sorted() -> (tempfile::TempDir, Db) {
        let (d, items, meta) =
            tests_support::setup(&[("a.jpg", "A"), ("sub/a.jpg", "A2"), ("b.jpg", "B")]);
        let plan = tests_support::make_plan(d.path(), items, Some(Resolution::DuplicatesFolder));
        let db = Db::open_in_memory().unwrap();
        let src = d.path().to_string_lossy().into_owned();
        run_batch(
            &db,
            BatchSpec {
                id: "b1",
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
        (d, db)
    }

    fn undo_all(db: &Db, choices: &HashMap<i64, UndoChoice>) -> UndoResult {
        let rows = db.undoable_moves("b1").unwrap();
        execute(db, &rows, choices, &mut |_, _| {}).unwrap()
    }

    #[test]
    fn happy_path_restores_everything_and_removes_created_folders() {
        let (d, db) = sorted();
        let rows = db.undoable_moves("b1").unwrap();
        assert!(preflight(&rows).issues.is_empty());
        let r = undo_all(&db, &HashMap::new());
        assert_eq!((r.restored, r.skipped, r.renamed), (3, 0, 0));
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.jpg")).unwrap(),
            "A"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("sub/a.jpg")).unwrap(),
            "A2"
        );
        assert!(
            !d.path().join("Photos").exists(),
            "Photos and a-duplicates removed"
        );
        assert_eq!(r.folders_removed, 2);
        assert_eq!(db.batch_summary("b1").unwrap().unwrap().status, "undone");
    }

    #[test]
    fn folder_with_user_files_is_kept() {
        let (d, db) = sorted();
        std::fs::write(d.path().join("Photos/mine.txt"), "x").unwrap();
        undo_all(&db, &HashMap::new());
        assert!(d.path().join("Photos/mine.txt").exists());
        assert!(!d.path().join("Photos/a-duplicates").exists());
    }

    #[test]
    fn missing_changed_and_occupied_need_a_choice() {
        let (d, db) = sorted();
        let root = d.path();
        std::fs::remove_file(root.join("Photos/b.jpg")).unwrap(); // missing
        std::fs::write(root.join("Photos/a.jpg"), "edited, longer").unwrap(); // changed
        std::fs::write(root.join("sub/a.jpg"), "new file here").unwrap(); // occupied
        let rows = db.undoable_moves("b1").unwrap();
        let p = preflight(&rows);
        let kinds = |name: &str| {
            p.issues
                .iter()
                .find(|i| i.moved_to.ends_with(name))
                .map(|i| i.kinds.clone())
                .unwrap()
        };
        assert_eq!(kinds("Photos/b.jpg"), vec![IssueKind::Missing]);
        assert_eq!(kinds("Photos/a.jpg"), vec![IssueKind::Changed]);
        assert_eq!(kinds("a-duplicates/a.jpg"), vec![IssueKind::Occupied]);

        // No choices: only missing gets recorded, nothing moves.
        let r = undo_all(&db, &HashMap::new());
        assert_eq!((r.restored, r.skipped, r.missing), (0, 2, 1));
        assert_eq!(db.moves_with_status("missing").unwrap().len(), 1);
        assert!(root.join("Photos/a.jpg").exists());

        // Force the changed one, rename the occupied one. Never overwrite.
        let rows = db.undoable_moves("b1").unwrap();
        let id = |name: &str| rows.iter().find(|r| r.moved_to.ends_with(name)).unwrap().id;
        let choices: HashMap<_, _> = [
            (id("Photos/a.jpg"), UndoChoice::Force),
            (id("a-duplicates/a.jpg"), UndoChoice::Rename),
        ]
        .into();
        let r = undo_all(&db, &choices);
        assert_eq!((r.restored, r.renamed), (2, 1));
        assert_eq!(
            std::fs::read_to_string(root.join("a.jpg")).unwrap(),
            "edited, longer"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("sub/a.jpg")).unwrap(),
            "new file here"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("sub/a-01.jpg")).unwrap(),
            "A2"
        );
        assert_eq!(db.batch_summary("b1").unwrap().unwrap().status, "undone");
    }

    #[test]
    fn force_on_occupied_still_never_overwrites() {
        let (d, db) = sorted();
        std::fs::write(d.path().join("b.jpg"), "someone else's").unwrap();
        let rows = db.undoable_moves("b1").unwrap();
        let b = rows
            .iter()
            .find(|r| r.moved_to.ends_with("Photos/b.jpg"))
            .unwrap();
        execute(
            &db,
            std::slice::from_ref(b),
            &[(b.id, UndoChoice::Force)].into(),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(d.path().join("b.jpg")).unwrap(),
            "someone else's"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("b-01.jpg")).unwrap(),
            "B"
        );
    }

    #[test]
    fn single_file_undo_leaves_the_rest() {
        let (d, db) = sorted();
        let rows = db.undoable_moves("b1").unwrap();
        let b = rows
            .iter()
            .find(|r| r.moved_to.ends_with("Photos/b.jpg"))
            .unwrap();
        let r = execute(
            &db,
            std::slice::from_ref(b),
            &HashMap::new(),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(r.restored, 1);
        assert!(d.path().join("b.jpg").exists() && d.path().join("Photos/a.jpg").exists());
        assert_eq!(
            db.batch_summary("b1").unwrap().unwrap().status,
            "partially_undone"
        );
        assert!(d.path().join("Photos").exists());
    }

    #[test]
    fn restores_into_a_deleted_source_subfolder() {
        let (d, db) = sorted();
        std::fs::remove_dir(d.path().join("sub")).unwrap();
        let r = undo_all(&db, &HashMap::new());
        assert_eq!(r.restored, 3);
        assert!(d.path().join("sub/a.jpg").exists());
    }
}
