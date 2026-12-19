//! Classification cache: the model's raw answer per (file content, model,
//! category set). Stores the AI's choice before the confidence threshold, so
//! changing the threshold never needs a re-run.

use super::{Db, DbError};
use rusqlite::{OptionalExtension, params};

#[derive(Debug, Clone, PartialEq)]
pub struct CachedAnswer {
    pub category: String,
    pub confidence: f32,
}

impl Db {
    pub fn cache_get(
        &self,
        file_hash: &str,
        model_id: &str,
        set_hash: &str,
    ) -> Result<Option<CachedAnswer>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT category, confidence FROM classification_cache
                 WHERE file_hash = ?1 AND model_id = ?2 AND category_set_hash = ?3",
                params![file_hash, model_id, set_hash],
                |r| {
                    Ok(CachedAnswer {
                        category: r.get(0)?,
                        confidence: r.get::<_, f64>(1)? as f32,
                    })
                },
            )
            .optional()?)
    }

    pub fn cache_put(
        &self,
        file_hash: &str,
        model_id: &str,
        set_hash: &str,
        a: &CachedAnswer,
    ) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR REPLACE INTO classification_cache (file_hash, model_id, category_set_hash, category, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![file_hash, model_id, set_hash, a.category, a.confidence as f64],
        )?;
        Ok(())
    }

    pub fn cache_count(&self) -> Result<u64, DbError> {
        let n: i64 =
            self.conn()
                .query_row("SELECT COUNT(*) FROM classification_cache", [], |r| {
                    r.get(0)
                })?;
        Ok(n.max(0) as u64)
    }

    pub fn cache_clear(&self) -> Result<usize, DbError> {
        Ok(self
            .conn()
            .execute("DELETE FROM classification_cache", [])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keyed_by_all_three() {
        let db = Db::open_in_memory().unwrap();
        let a = CachedAnswer {
            category: "photos".into(),
            confidence: 0.875,
        };
        db.cache_put("h1", "m1", "s1", &a).unwrap();
        assert_eq!(db.cache_get("h1", "m1", "s1").unwrap(), Some(a));
        assert_eq!(db.cache_get("h1", "m2", "s1").unwrap(), None, "other model");
        assert_eq!(
            db.cache_get("h1", "m1", "s2").unwrap(),
            None,
            "other categories"
        );
        assert_eq!(db.cache_count().unwrap(), 1);
        assert_eq!(db.cache_clear().unwrap(), 1);
        assert_eq!(db.cache_count().unwrap(), 0);
        assert_eq!(db.cache_get("h1", "m1", "s1").unwrap(), None);
    }
}
