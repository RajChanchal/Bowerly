//! Launch-time recovery: brings the database back in line with the disk after
//! a crash or power loss in the middle of a move or an undo.
//!
//! `pending` (a move was about to happen):
//! - only at `moved_to`   → it happened: `moved`
//! - only at `moved_from` → it didn't: drop the row
//! - at both              → an interrupted cross-volume copy: remove the
//!   copy if it is partial or identical (the source is intact), drop the row
//! - at neither           → `missing`
//!
//! `undoing` (a restore was about to happen), with `restored_to`:
//! - only at the restore path → `undone`; still at `moved_to` → back to `moved`
//!
//! `running` batches become `interrupted` (or are removed if nothing moved).

use super::{fsops, mover};
use crate::db::{Db, DbError};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub confirmed: u32,
    pub dropped: u32,
    pub missing: u32,
    pub restored: u32,
    pub reverted: u32,
    pub interrupted_batches: u32,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        *self == Report::default()
    }
}

fn is_file(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

pub fn reconcile(db: &Db) -> Result<Report, DbError> {
    let mut r = Report::default();

    for row in db.moves_with_status("pending")? {
        let (from, to) = (Path::new(&row.moved_from), Path::new(&row.moved_to));
        match (is_file(from), is_file(to)) {
            (false, true) => {
                let mtime = std::fs::metadata(to).ok().and_then(|m| fsops::mtime_ms(&m));
                db.commit_chunk(&[(row.id, mtime)], &[])?;
                r.confirmed += 1;
            }
            (true, false) => {
                db.delete_move(row.id)?;
                r.dropped += 1;
            }
            (true, true) => {
                let partial = std::fs::metadata(to).is_ok_and(|m| m.len() < row.file_size);
                let identical = crate::scan::hash_file(to).is_ok_and(|h| h == row.file_hash);
                if partial || identical {
                    let _ = std::fs::remove_file(to);
                }
                db.delete_move(row.id)?;
                r.dropped += 1;
            }
            (false, false) => {
                db.set_move_status(row.id, "missing")?;
                r.missing += 1;
            }
        }
    }

    let mut touched = std::collections::BTreeSet::new();
    for row in db.moves_with_status("undoing")? {
        touched.insert(row.batch_id.clone());
        let to = Path::new(&row.moved_to);
        let back = row.restored_to.as_deref().map(Path::new);
        match (is_file(to), back.is_some_and(is_file)) {
            (false, true) => {
                db.finish_undo(&[row.id], &[], &[])?;
                r.restored += 1;
            }
            (true, _) => {
                db.finish_undo(&[], &[row.id], &[])?;
                r.reverted += 1;
            }
            (false, false) => {
                db.finish_undo(&[], &[], &[row.id])?;
                r.missing += 1;
            }
        }
    }

    for id in db.batches_with_status("running")? {
        mover::cleanup_empty_folders(db, &id)?;
        if db.move_count(&id)? == 0 {
            db.delete_batch(&id)?;
        } else {
            db.finish_batch(&id, "interrupted")?;
            r.interrupted_batches += 1;
        }
    }
    for id in touched {
        mover::cleanup_empty_folders(db, &id)?;
        db.recompute_batch_status(&id)?;
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::mover::{self, MoveMeta};
    use crate::core::planner::{PlannedMove, Resolution};
    use std::collections::HashMap;

    /// Simulates a crash after step 1 (rows pending) and optionally after
    /// moving the first `moved` files (step 2), before step 3.
    fn crash_after(moved: usize) -> (tempfile::TempDir, Db, Vec<PlannedMove>) {
        let (d, items, meta): (_, _, HashMap<u32, MoveMeta>) =
            mover::tests_support::setup(&[("a.jpg", "A"), ("b.jpg", "BB"), ("c.jpg", "CCC")]);
        let plan = mover::tests_support::make_plan(d.path(), items, Some(Resolution::Rename));
        let db = Db::open_in_memory().unwrap();
        db.create_batch("b", &d.path().to_string_lossy(), None)
            .unwrap();
        for f in &plan.folders {
            db.add_created_folder("b", &f.path.to_string_lossy(), f.kind.as_str())
                .unwrap();
            std::fs::create_dir(&f.path).unwrap();
        }
        let rows: Vec<_> = plan
            .moves
            .iter()
            .map(|m| mover::new_move(m, &meta[&m.id]))
            .collect();
        db.insert_pending("b", &rows).unwrap();
        for m in plan.moves.iter().take(moved) {
            mover::perform(m, &meta[&m.id]).unwrap();
        }
        (d, db, plan.moves)
    }

    #[test]
    fn crash_before_any_move_drops_rows_and_batch() {
        let (d, db, _) = crash_after(0);
        let r = reconcile(&db).unwrap();
        assert_eq!((r.dropped, r.confirmed, r.interrupted_batches), (3, 0, 0));
        assert!(db.all_moves().unwrap().is_empty());
        assert!(db.batch_summary("b").unwrap().is_none());
        assert!(
            !d.path().join("Photos").exists(),
            "empty created folder removed"
        );
        assert!(d.path().join("a.jpg").exists());
    }

    #[test]
    fn crash_mid_chunk_keeps_what_moved() {
        let (d, db, moves) = crash_after(2);
        let r = reconcile(&db).unwrap();
        assert_eq!((r.confirmed, r.dropped, r.interrupted_batches), (2, 1, 1));
        let moved = db.moves_with_status("moved").unwrap();
        assert_eq!(moved.len(), 2);
        assert!(moved.iter().all(|m| Path::new(&m.moved_to).exists()));
        assert!(moves[2].from.exists());
        assert_eq!(
            db.batch_summary("b").unwrap().unwrap().status,
            "interrupted"
        );
        assert!(d.path().join("Photos").exists());
        // Idempotent.
        assert!(reconcile(&db).unwrap().is_empty());
    }

    #[test]
    fn interrupted_cross_volume_copy_is_cleaned() {
        let (_d, db, moves) = crash_after(0);
        // A partial copy at the target, source intact.
        std::fs::write(&moves[2].to, "C").unwrap();
        // A full identical copy for another.
        std::fs::copy(&moves[1].from, &moves[1].to).unwrap();
        reconcile(&db).unwrap();
        assert!(!moves[2].to.exists() && moves[2].from.exists());
        assert!(!moves[1].to.exists() && moves[1].from.exists());
    }

    #[test]
    fn vanished_file_is_marked_missing() {
        let (_d, db, moves) = crash_after(1);
        std::fs::remove_file(&moves[0].to).unwrap();
        let r = reconcile(&db).unwrap();
        assert_eq!(r.missing, 1);
        assert_eq!(db.moves_with_status("missing").unwrap().len(), 1);
    }

    #[test]
    fn interrupted_undo_is_resolved_both_ways() {
        let (_d, db, moves) = crash_after(3);
        reconcile(&db).unwrap();
        let rows = db.moves_with_status("moved").unwrap();
        let a = rows.iter().find(|r| r.moved_to.ends_with("a.jpg")).unwrap();
        let b = rows.iter().find(|r| r.moved_to.ends_with("b.jpg")).unwrap();
        db.begin_undo(&[(a.id, a.moved_from.clone()), (b.id, b.moved_from.clone())])
            .unwrap();
        // a was restored before the crash, b wasn't.
        crate::core::fsops::rename_noreplace(Path::new(&a.moved_to), Path::new(&a.moved_from))
            .unwrap();
        let r = reconcile(&db).unwrap();
        assert_eq!((r.restored, r.reverted), (1, 1));
        assert_eq!(db.get_move(a.id).unwrap().unwrap().status, "undone");
        assert_eq!(db.get_move(b.id).unwrap().unwrap().status, "moved");
        assert_eq!(
            db.batch_summary("b").unwrap().unwrap().status,
            "partially_undone"
        );
        let _ = moves;
    }
}
