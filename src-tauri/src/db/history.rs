//! Move history: batches, the folders each batch created, and one row per
//! moved file. Writes are grouped per chunk of files (one transaction each),
//! so a 10k-file sort doesn't pay one fsync per row.

use super::{Db, DbError};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct NewMove {
    pub file_name: String,
    pub original_file_name: String,
    pub moved_from: String,
    pub moved_to: String,
    pub file_ext: Option<String>,
    pub file_kind: String,
    pub file_size: u64,
    pub file_hash: String,
    pub category: String,
    pub ai_confidence: Option<f32>,
    pub duplicate_action: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoveRow {
    pub id: i64,
    pub batch_id: String,
    pub file_name: String,
    pub original_file_name: String,
    pub moved_from: String,
    pub moved_to: String,
    pub file_ext: Option<String>,
    pub file_kind: String,
    pub file_size: u64,
    pub file_mtime_ms: Option<i64>,
    pub file_hash: String,
    pub category: String,
    pub ai_confidence: Option<f32>,
    pub duplicate_action: String,
    pub moved_at: String,
    pub status: String,
    pub restored_to: Option<String>,
    pub undone_at: Option<String>,
}

const MOVE_COLS: &str =
    "id, batch_id, file_name, original_file_name, moved_from, moved_to, file_ext,
    file_kind, file_size, file_mtime_ms, file_hash, category, ai_confidence, duplicate_action,
    moved_at, status, restored_to, undone_at";

fn move_row(r: &Row<'_>) -> rusqlite::Result<MoveRow> {
    Ok(MoveRow {
        id: r.get(0)?,
        batch_id: r.get(1)?,
        file_name: r.get(2)?,
        original_file_name: r.get(3)?,
        moved_from: r.get(4)?,
        moved_to: r.get(5)?,
        file_ext: r.get(6)?,
        file_kind: r.get(7)?,
        file_size: r.get::<_, i64>(8)? as u64,
        file_mtime_ms: r.get(9)?,
        file_hash: r.get(10)?,
        category: r.get(11)?,
        ai_confidence: r.get::<_, Option<f64>>(12)?.map(|v| v as f32),
        duplicate_action: r.get(13)?,
        moved_at: r.get(14)?,
        status: r.get(15)?,
        restored_to: r.get(16)?,
        undone_at: r.get(17)?,
    })
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CategoryCount {
    pub category: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BatchSummary {
    pub id: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub source_folder: String,
    pub file_count: u32,
    pub model_used: Option<String>,
    pub status: String,
    /// Files still in their sorted place (undoable).
    pub moved: u32,
    pub undone: u32,
    pub missing: u32,
    pub total_size: u64,
    pub categories: Vec<CategoryCount>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BatchQuery {
    /// File name contains (case-insensitive).
    pub search: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    /// ISO-8601 lower bound for `started_at`.
    pub since: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
    #[serde(skip)]
    pub id: Option<String>,
}

/// `LIKE` pattern for "contains", with `%`/`_` in the user's text escaped.
fn contains_pattern(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// Batch status after undo work: all restored → undone, some → partially.
pub const RECOMPUTE_STATUS_SQL: &str = "UPDATE batches SET status = CASE
        WHEN (SELECT COUNT(*) FROM moves WHERE batch_id = ?1 AND status = 'undone') = 0 THEN status
        WHEN (SELECT COUNT(*) FROM moves WHERE batch_id = ?1 AND status IN ('moved','pending','undoing')) = 0 THEN 'undone'
        ELSE 'partially_undone' END
     WHERE id = ?1 AND status != 'running'";

impl Db {
    pub fn create_batch(
        &self,
        id: &str,
        source_folder: &str,
        model_used: Option<&str>,
    ) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO batches (id, source_folder, model_used, status) VALUES (?1, ?2, ?3, 'running')",
            params![id, source_folder, model_used],
        )?;
        Ok(())
    }

    /// Recorded BEFORE the folder is created, so a crash can't leave a folder
    /// Bowerly made that undo doesn't know about.
    pub fn add_created_folder(
        &self,
        batch_id: &str,
        path: &str,
        kind: &str,
    ) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR IGNORE INTO batch_created_folders (batch_id, path, kind) VALUES (?1, ?2, ?3)",
            params![batch_id, path, kind],
        )?;
        Ok(())
    }

    pub fn remove_created_folder(&self, batch_id: &str, path: &str) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM batch_created_folders WHERE batch_id = ?1 AND path = ?2",
            params![batch_id, path],
        )?;
        Ok(())
    }

    pub fn created_folders(&self, batch_id: &str) -> Result<Vec<(String, String)>, DbError> {
        let conn = self.conn();
        let mut st = conn.prepare(
            "SELECT path, kind FROM batch_created_folders WHERE batch_id = ?1 ORDER BY length(path) DESC",
        )?;
        let rows = st
            .query_map([batch_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Step 1 of the intent log: one transaction for the whole chunk.
    pub fn insert_pending(&self, batch_id: &str, rows: &[NewMove]) -> Result<Vec<i64>, DbError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut ids = Vec::with_capacity(rows.len());
        {
            let mut st = tx.prepare(
                "INSERT INTO moves (batch_id, file_name, original_file_name, moved_from, moved_to, file_ext,
                    file_kind, file_size, file_hash, category, ai_confidence, duplicate_action, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'pending')",
            )?;
            for m in rows {
                st.execute(params![
                    batch_id,
                    m.file_name,
                    m.original_file_name,
                    m.moved_from,
                    m.moved_to,
                    m.file_ext,
                    m.file_kind,
                    m.file_size as i64,
                    m.file_hash,
                    m.category,
                    m.ai_confidence.map(f64::from),
                    m.duplicate_action,
                ])?;
                ids.push(tx.last_insert_rowid());
            }
        }
        tx.commit()?;
        Ok(ids)
    }

    /// Step 3: moved rows become `moved`; rows whose file didn't move are dropped.
    pub fn commit_chunk(
        &self,
        moved: &[(i64, Option<i64>)],
        failed: &[i64],
    ) -> Result<(), DbError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut ok = tx.prepare(
                "UPDATE moves SET status = 'moved', file_mtime_ms = ?2,
                    moved_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            )?;
            for (id, mtime) in moved {
                ok.execute(params![id, mtime])?;
            }
            let mut del = tx.prepare("DELETE FROM moves WHERE id = ?1")?;
            for id in failed {
                del.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn finish_batch(&self, id: &str, status: &str) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE batches SET status = ?2, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                file_count = (SELECT COUNT(*) FROM moves WHERE batch_id = ?1)
             WHERE id = ?1",
            params![id, status],
        )?;
        Ok(())
    }

    pub fn delete_batch(&self, id: &str) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM batches WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn move_count(&self, batch_id: &str) -> Result<u32, DbError> {
        Ok(self.conn().query_row(
            "SELECT COUNT(*) FROM moves WHERE batch_id = ?1",
            [batch_id],
            |r| r.get(0),
        )?)
    }

    pub fn moves_with_status(&self, status: &str) -> Result<Vec<MoveRow>, DbError> {
        let conn = self.conn();
        let mut st = conn.prepare(&format!(
            "SELECT {MOVE_COLS} FROM moves WHERE status = ?1 ORDER BY id"
        ))?;
        let rows = st
            .query_map([status], move_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn get_move(&self, id: i64) -> Result<Option<MoveRow>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {MOVE_COLS} FROM moves WHERE id = ?1"),
                [id],
                move_row,
            )
            .optional()?)
    }

    pub fn set_move_status(&self, id: i64, status: &str) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE moves SET status = ?2 WHERE id = ?1",
            params![id, status],
        )?;
        Ok(())
    }

    pub fn delete_move(&self, id: i64) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM moves WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Undo step 1: intent with the exact restore path, one transaction.
    pub fn begin_undo(&self, rows: &[(i64, String)]) -> Result<(), DbError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare(
                "UPDATE moves SET status = 'undoing', restored_to = ?2 WHERE id = ?1 AND status = 'moved'",
            )?;
            for (id, to) in rows {
                st.execute(params![id, to])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Undo step 3: restored → `undone`; failed → back to `moved`;
    /// missing → `missing`.
    pub fn finish_undo(
        &self,
        undone: &[i64],
        reverted: &[i64],
        missing: &[i64],
    ) -> Result<(), DbError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut ok = tx.prepare(
                "UPDATE moves SET status = 'undone', undone_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            )?;
            for id in undone {
                ok.execute([id])?;
            }
            let mut back =
                tx.prepare("UPDATE moves SET status = 'moved', restored_to = NULL WHERE id = ?1")?;
            for id in reverted {
                back.execute([id])?;
            }
            let mut gone = tx.prepare("UPDATE moves SET status = 'missing' WHERE id = ?1")?;
            for id in missing {
                gone.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn recompute_batch_status(&self, batch_id: &str) -> Result<(), DbError> {
        self.conn().execute(RECOMPUTE_STATUS_SQL, [batch_id])?;
        Ok(())
    }

    pub fn batches_with_status(&self, status: &str) -> Result<Vec<String>, DbError> {
        let conn = self.conn();
        let mut st = conn.prepare("SELECT id FROM batches WHERE status = ?1")?;
        let rows = st
            .query_map([status], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Rows of a batch that can be undone (still `moved`), newest first.
    pub fn undoable_moves(&self, batch_id: &str) -> Result<Vec<MoveRow>, DbError> {
        let conn = self.conn();
        let mut st = conn.prepare(&format!(
            "SELECT {MOVE_COLS} FROM moves WHERE batch_id = ?1 AND status = 'moved' ORDER BY id DESC"
        ))?;
        let rows = st
            .query_map([batch_id], move_row)?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// The newest finished batch that still has files to restore.
    pub fn last_undoable_batch(&self) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT b.id FROM batches b
                 WHERE b.status != 'running'
                   AND EXISTS (SELECT 1 FROM moves m WHERE m.batch_id = b.id AND m.status = 'moved')
                 ORDER BY b.started_at DESC, b.rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn list_batches(&self, q: &BatchQuery) -> Result<Vec<BatchSummary>, DbError> {
        let mut sql = String::from(
            "SELECT b.id, b.started_at, b.finished_at, b.source_folder, b.file_count, b.model_used, b.status,
                    COALESCE(SUM(m.status = 'moved'), 0), COALESCE(SUM(m.status = 'undone'), 0),
                    COALESCE(SUM(m.status = 'missing'), 0), COALESCE(SUM(m.file_size), 0)
             FROM batches b LEFT JOIN moves m ON m.batch_id = b.id WHERE 1=1",
        );
        let mut args: Vec<String> = vec![];
        if let Some(s) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            args.push(contains_pattern(s));
            sql += &format!(
                " AND EXISTS (SELECT 1 FROM moves x WHERE x.batch_id = b.id AND x.file_name LIKE ?{} ESCAPE '\\')",
                args.len()
            );
        }
        if let Some(id) = &q.id {
            args.push(id.clone());
            sql += &format!(" AND b.id = ?{}", args.len());
        }
        if let Some(s) = q.status.as_deref().filter(|s| !s.is_empty()) {
            args.push(s.to_string());
            sql += &format!(" AND b.status = ?{}", args.len());
        }
        if let Some(c) = q.category.as_deref().filter(|s| !s.is_empty()) {
            args.push(c.to_string());
            sql += &format!(
                " AND EXISTS (SELECT 1 FROM moves x WHERE x.batch_id = b.id AND x.category = ?{})",
                args.len()
            );
        }
        if let Some(since) = q.since.as_deref().filter(|s| !s.is_empty()) {
            args.push(since.to_string());
            sql += &format!(" AND b.started_at >= ?{}", args.len());
        }
        sql += &format!(
            " GROUP BY b.id ORDER BY b.started_at DESC, b.rowid DESC LIMIT {} OFFSET {}",
            q.limit.unwrap_or(50),
            q.offset.unwrap_or(0)
        );
        let conn = self.conn();
        let mut st = conn.prepare(&sql)?;
        let mut out: Vec<BatchSummary> = st
            .query_map(params_from_iter(args.iter()), |r| {
                Ok(BatchSummary {
                    id: r.get(0)?,
                    started_at: r.get(1)?,
                    finished_at: r.get(2)?,
                    source_folder: r.get(3)?,
                    file_count: r.get(4)?,
                    model_used: r.get(5)?,
                    status: r.get(6)?,
                    moved: r.get(7)?,
                    undone: r.get(8)?,
                    missing: r.get(9)?,
                    total_size: r.get::<_, i64>(10)? as u64,
                    categories: vec![],
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut cats = conn.prepare(
            "SELECT category, COUNT(*) FROM moves WHERE batch_id = ?1 GROUP BY category ORDER BY COUNT(*) DESC",
        )?;
        for b in &mut out {
            b.categories = cats
                .query_map([&b.id], |r| {
                    Ok(CategoryCount {
                        category: r.get(0)?,
                        count: r.get(1)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
        }
        Ok(out)
    }

    pub fn batch_summary(&self, id: &str) -> Result<Option<BatchSummary>, DbError> {
        Ok(self
            .list_batches(&BatchQuery {
                id: Some(id.to_string()),
                ..Default::default()
            })?
            .pop())
    }

    pub fn batch_moves(
        &self,
        batch_id: &str,
        search: Option<&str>,
    ) -> Result<Vec<MoveRow>, DbError> {
        let conn = self.conn();
        let search = search.map(str::trim).filter(|s| !s.is_empty());
        let sql = format!(
            "SELECT {MOVE_COLS} FROM moves WHERE batch_id = ?1 {} ORDER BY category, file_name COLLATE NOCASE",
            if search.is_some() {
                "AND file_name LIKE ?2 ESCAPE '\\'"
            } else {
                ""
            }
        );
        let mut st = conn.prepare(&sql)?;
        let rows = match search {
            Some(s) => st.query_map(params![batch_id, contains_pattern(s)], move_row)?,
            None => st.query_map([batch_id], move_row)?,
        }
        .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn all_moves(&self) -> Result<Vec<MoveRow>, DbError> {
        let conn = self.conn();
        let mut st = conn.prepare(&format!("SELECT {MOVE_COLS} FROM moves ORDER BY id"))?;
        let rows = st.query_map([], move_row)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Deletes every finished batch and its rows. Files are not touched, but
    /// they can no longer be undone.
    pub fn delete_history(&self) -> Result<usize, DbError> {
        Ok(self
            .conn()
            .execute("DELETE FROM batches WHERE status != 'running'", [])?)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn new_move(name: &str, cat: &str) -> NewMove {
        NewMove {
            file_name: name.into(),
            original_file_name: name.into(),
            moved_from: format!("/r/{name}"),
            moved_to: format!("/r/{cat}/{name}"),
            file_ext: Some("jpg".into()),
            file_kind: "image".into(),
            file_size: 10,
            file_hash: "h".into(),
            category: cat.into(),
            ai_confidence: Some(0.9),
            duplicate_action: "none".into(),
        }
    }

    #[test]
    fn intent_log_roundtrip_and_summary() {
        let db = Db::open_in_memory().unwrap();
        db.create_batch("b1", "/r", Some("m")).unwrap();
        db.add_created_folder("b1", "/r/photos", "category")
            .unwrap();
        let ids = db
            .insert_pending(
                "b1",
                &[
                    new_move("a.jpg", "photos"),
                    new_move("b_1%.jpg", "photos"),
                    new_move("c.pdf", "docs"),
                ],
            )
            .unwrap();
        assert_eq!(db.moves_with_status("pending").unwrap().len(), 3);
        db.commit_chunk(&[(ids[0], Some(5)), (ids[1], None)], &[ids[2]])
            .unwrap();
        db.finish_batch("b1", "completed").unwrap();
        let b = db.batch_summary("b1").unwrap().unwrap();
        assert_eq!(
            (b.status.as_str(), b.file_count, b.moved),
            ("completed", 2, 2)
        );
        assert_eq!(
            b.categories,
            vec![CategoryCount {
                category: "photos".into(),
                count: 2
            }]
        );
        assert_eq!(db.get_move(ids[0]).unwrap().unwrap().file_mtime_ms, Some(5));
        assert_eq!(db.last_undoable_batch().unwrap().as_deref(), Some("b1"));

        // Search escapes LIKE wildcards: "_1%" matches literally only.
        let q = |s: &str| {
            db.list_batches(&BatchQuery {
                search: Some(s.into()),
                ..Default::default()
            })
            .unwrap()
            .len()
        };
        assert_eq!(q("B_1%"), 1);
        assert_eq!(q("a_j"), 0);
        assert_eq!(db.batch_moves("b1", Some("A.J")).unwrap().len(), 1);
        let by_cat = db
            .list_batches(&BatchQuery {
                category: Some("docs".into()),
                ..Default::default()
            })
            .unwrap();
        assert!(by_cat.is_empty(), "failed row was dropped");
    }

    #[test]
    fn undo_status_rollup() {
        let db = Db::open_in_memory().unwrap();
        db.create_batch("b", "/r", None).unwrap();
        let ids = db
            .insert_pending("b", &[new_move("a", "x"), new_move("b", "x")])
            .unwrap();
        db.commit_chunk(&[(ids[0], None), (ids[1], None)], &[])
            .unwrap();
        db.finish_batch("b", "completed").unwrap();
        db.begin_undo(&[(ids[0], "/r/a".into())]).unwrap();
        assert_eq!(db.get_move(ids[0]).unwrap().unwrap().status, "undoing");
        db.finish_undo(&[ids[0]], &[], &[]).unwrap();
        db.recompute_batch_status("b").unwrap();
        assert_eq!(
            db.batch_summary("b").unwrap().unwrap().status,
            "partially_undone"
        );
        db.finish_undo(&[], &[], &[ids[1]]).unwrap();
        db.recompute_batch_status("b").unwrap();
        assert_eq!(db.batch_summary("b").unwrap().unwrap().status, "undone");
        assert_eq!(db.last_undoable_batch().unwrap(), None);
        assert_eq!(db.delete_history().unwrap(), 1);
        assert!(db.all_moves().unwrap().is_empty(), "rows cascade");
    }
}
