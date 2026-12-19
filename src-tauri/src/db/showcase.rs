//! The Showcase's own lists: pinned files, recently used files and folders,
//! and what Bowerly sorted (read from the move history).

use super::{Db, DbError};
use rusqlite::params;
use std::collections::HashMap;

/// Recently used files kept; older ones drop off.
pub const RECENT_FILES: i64 = 300;
/// Recently opened folders kept.
pub const RECENT_FOLDERS: i64 = 8;
/// More sorted files than this aren't listed (the newest are kept).
pub const MAX_SORTED: i64 = 200_000;

/// SQLite ISO-8601 text → ms since the Unix epoch.
const MS: &str = "CAST((julianday(moved_at) - 2440587.5) * 86400000 AS INTEGER)";

/// A file a sort moved, where it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct SortedRow {
    pub path: String,
    pub category: String,
    pub batch_id: String,
    pub moved_at_ms: i64,
    pub size: u64,
    pub mtime_ms: Option<i64>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Db {
    pub fn pin_file(&self, path: &str) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR IGNORE INTO pinned_files (path, pinned_at) VALUES (?1, ?2)",
            params![path, now_ms()],
        )?;
        Ok(())
    }

    pub fn unpin_file(&self, path: &str) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM pinned_files WHERE path = ?1", [path])?;
        Ok(())
    }

    /// (path, pinned at), newest first.
    pub fn pinned_files(&self) -> Result<Vec<(String, i64)>, DbError> {
        let c = self.conn();
        let mut st =
            c.prepare("SELECT path, pinned_at FROM pinned_files ORDER BY pinned_at DESC")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Marks files as just used (opened, copied, dragged out). The first path
    /// counts as the most recent.
    pub fn touch_recent(&self, paths: &[String]) -> Result<(), DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let now = now_ms();
        {
            let mut st = tx.prepare(
                "INSERT INTO recent_files (path, used_at) VALUES (?1, ?2)
                 ON CONFLICT(path) DO UPDATE SET used_at = excluded.used_at",
            )?;
            for (i, p) in paths.iter().enumerate() {
                st.execute(params![p, now - i as i64])?;
            }
        }
        tx.execute(
            "DELETE FROM recent_files WHERE path NOT IN
                (SELECT path FROM recent_files ORDER BY used_at DESC LIMIT ?1)",
            [RECENT_FILES],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn forget_recent(&self, paths: &[String]) -> Result<(), DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        for p in paths {
            tx.execute("DELETE FROM recent_files WHERE path = ?1", [p])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// (path, used at), newest first.
    pub fn recent_files(&self) -> Result<Vec<(String, i64)>, DbError> {
        let c = self.conn();
        let mut st = c.prepare("SELECT path, used_at FROM recent_files ORDER BY used_at DESC")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn touch_folder(&self, path: &str) -> Result<(), DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO recent_folders (path, opened_at) VALUES (?1, ?2)
             ON CONFLICT(path) DO UPDATE SET opened_at = excluded.opened_at",
            params![path, now_ms()],
        )?;
        tx.execute(
            "DELETE FROM recent_folders WHERE path NOT IN
                (SELECT path FROM recent_folders ORDER BY opened_at DESC LIMIT ?1)",
            [RECENT_FOLDERS],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn recent_folders(&self) -> Result<Vec<String>, DbError> {
        let c = self.conn();
        let mut st = c.prepare("SELECT path FROM recent_folders ORDER BY opened_at DESC")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Clears recently used files and folders (pins stay).
    pub fn clear_recent(&self) -> Result<(), DbError> {
        let c = self.conn();
        c.execute("DELETE FROM recent_files", [])?;
        c.execute("DELETE FROM recent_folders", [])?;
        Ok(())
    }

    /// After files moved: pins, recents and face data follow them.
    pub fn relink_paths(&self, moved: &[(String, String)]) -> Result<(), DbError> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        for (from, to) in moved {
            for table in ["pinned_files", "recent_files", "face_files"] {
                tx.execute(
                    &format!("UPDATE OR IGNORE {table} SET path = ?2 WHERE path = ?1"),
                    params![from, to],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Files sorts moved and haven't been undone, newest first, at their
    /// current place: a file the Showcase moved on afterwards is followed.
    pub fn sorted_files(&self) -> Result<Vec<SortedRow>, DbError> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT moved_from, moved_to FROM moves
             WHERE status = 'moved' AND category = 'showcase' ORDER BY id",
        )?;
        let next: HashMap<String, String> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut st = c.prepare(&format!(
            "SELECT moved_to, category, batch_id, {MS}, file_size, file_mtime_ms FROM moves
             WHERE status = 'moved' AND category != 'showcase'
             ORDER BY moved_at DESC, id DESC LIMIT ?1"
        ))?;
        let rows = st.query_map([MAX_SORTED], |r| {
            Ok(SortedRow {
                path: r.get(0)?,
                category: r.get(1)?,
                batch_id: r.get(2)?,
                moved_at_ms: r.get(3)?,
                size: r.get::<_, i64>(4)? as u64,
                mtime_ms: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            let mut row = row?;
            // A bounded walk: a cycle (moved away and back) can't loop forever.
            for _ in 0..32 {
                match next.get(&row.path) {
                    Some(to) if *to != row.path => row.path = to.clone(),
                    _ => break,
                }
            }
            out.push(row);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::history::tests::new_move;

    #[test]
    fn recent_lists_are_trimmed_and_ordered() {
        let db = Db::open_in_memory().unwrap();
        db.touch_recent(&["/a".into(), "/b".into()]).unwrap();
        let r = db.recent_files().unwrap();
        assert_eq!(r[0].0, "/a");
        for i in 0..RECENT_FOLDERS + 3 {
            db.touch_folder(&format!("/f{i}")).unwrap();
        }
        assert_eq!(db.recent_folders().unwrap().len() as i64, RECENT_FOLDERS);
        db.pin_file("/a").unwrap();
        db.pin_file("/a").unwrap();
        assert_eq!(db.pinned_files().unwrap().len(), 1);
        db.relink_paths(&[("/a".into(), "/z".into())]).unwrap();
        assert_eq!(db.pinned_files().unwrap()[0].0, "/z");
        assert!(db.recent_files().unwrap().iter().any(|(p, _)| p == "/z"));
        db.clear_recent().unwrap();
        assert!(db.recent_files().unwrap().is_empty());
        assert_eq!(db.pinned_files().unwrap().len(), 1);
    }

    #[test]
    fn sorted_files_follow_later_showcase_moves() {
        let db = Db::open_in_memory().unwrap();
        db.create_batch("b1", "/src", None).unwrap();
        let mut m = new_move("a.jpg", "Images");
        m.moved_from = "/src/a.jpg".into();
        m.moved_to = "/src/Images/a.jpg".into();
        let ids = db.insert_pending("b1", &[m]).unwrap();
        db.set_move_status(ids[0], "moved").unwrap();

        db.create_batch("b2", "/out", None).unwrap();
        let mut s = new_move("a.jpg", "showcase");
        s.moved_from = "/src/Images/a.jpg".into();
        s.moved_to = "/out/a.jpg".into();
        let ids = db.insert_pending("b2", &[s]).unwrap();
        db.set_move_status(ids[0], "moved").unwrap();

        let rows = db.sorted_files().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, "/out/a.jpg");
        assert_eq!(rows[0].category, "Images");
        assert!(rows[0].moved_at_ms > 1_600_000_000_000);
    }
}
