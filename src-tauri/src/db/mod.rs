//! Local SQLite database (`bowerly.db` in the app-data dir): WAL mode,
//! `synchronous=FULL`, versioned migrations tracked in `PRAGMA user_version`.
//! One connection behind a mutex: writes are small and serialised anyway.

pub mod cache;
pub mod categories;
pub mod faces;
pub mod history;
pub mod showcase;

use rusqlite::Connection;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

/// Append-only. Never edit a released migration; add a new one.
const MIGRATIONS: &[&str] = &[
    // 1 (M4): classification cache.
    "CREATE TABLE classification_cache (
        file_hash         TEXT NOT NULL,
        model_id          TEXT NOT NULL,
        category_set_hash TEXT NOT NULL,
        category          TEXT NOT NULL,
        confidence        REAL NOT NULL,
        created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
        PRIMARY KEY (file_hash, model_id, category_set_hash)
    ) WITHOUT ROWID;",
    // 2 (M5): move history. A `moves` row is written as `pending` BEFORE the
    // file moves and set to `moved` after (intent log, see core::mover), so
    // the database and the disk can always be reconciled after a crash.
    "CREATE TABLE batches (
        id            TEXT PRIMARY KEY,
        started_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
        finished_at   TEXT,
        source_folder TEXT NOT NULL,
        file_count    INTEGER NOT NULL DEFAULT 0,
        model_used    TEXT,
        status        TEXT NOT NULL CHECK (status IN
            ('running','completed','cancelled','interrupted','undone','partially_undone'))
    );
    CREATE INDEX batches_started_at ON batches(started_at);
    CREATE TABLE batch_created_folders (
        batch_id TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
        path     TEXT NOT NULL,
        kind     TEXT NOT NULL CHECK (kind IN ('category','duplicates','needs_review')),
        PRIMARY KEY (batch_id, path)
    );
    CREATE TABLE moves (
        id                 INTEGER PRIMARY KEY,
        batch_id           TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
        file_name          TEXT NOT NULL,
        original_file_name TEXT NOT NULL,
        moved_from         TEXT NOT NULL,
        moved_to           TEXT NOT NULL,
        file_ext           TEXT,
        file_kind          TEXT NOT NULL,
        file_size          INTEGER NOT NULL,
        file_mtime_ms      INTEGER,
        file_hash          TEXT NOT NULL,
        category           TEXT NOT NULL,
        ai_confidence      REAL,
        duplicate_action   TEXT NOT NULL DEFAULT 'none'
            CHECK (duplicate_action IN ('none','duplicates-folder','renamed')),
        moved_at           TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
        status             TEXT NOT NULL CHECK (status IN ('pending','moved','undoing','undone','missing')),
        restored_to        TEXT,
        undone_at          TEXT
    );
    CREATE INDEX moves_file_name ON moves(file_name COLLATE NOCASE);
    CREATE INDEX moves_category  ON moves(category);
    CREATE INDEX moves_batch_id  ON moves(batch_id);
    CREATE INDEX moves_moved_at  ON moves(moved_at);
    CREATE INDEX moves_status    ON moves(status);",
    // 3 (M6): faces for the Showcase's People filter. Faceprints never leave
    // the device; Settings → Delete face data clears all three tables.
    "CREATE TABLE face_files (
        path       TEXT PRIMARY KEY,
        name       TEXT NOT NULL,
        size       INTEGER NOT NULL,
        mtime_ms   INTEGER,
        width      INTEGER NOT NULL,
        height     INTEGER NOT NULL,
        face_count INTEGER NOT NULL,
        scanned_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
    );
    CREATE INDEX face_files_identity ON face_files(size, mtime_ms, name);
    CREATE TABLE people (
        id         INTEGER PRIMARY KEY,
        name       TEXT,
        centroid   BLOB NOT NULL,
        face_count INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
    );
    CREATE TABLE faces (
        id        INTEGER PRIMARY KEY,
        path      TEXT NOT NULL REFERENCES face_files(path) ON DELETE CASCADE ON UPDATE CASCADE,
        x         REAL NOT NULL,
        y         REAL NOT NULL,
        w         REAL NOT NULL,
        h         REAL NOT NULL,
        score     REAL NOT NULL,
        embedding BLOB NOT NULL,
        person_id INTEGER REFERENCES people(id) ON DELETE SET NULL
    );
    CREATE INDEX faces_path   ON faces(path);
    CREATE INDEX faces_person ON faces(person_id);",
    // 4 (M6): the Showcase's Pinned and Recent lists. Paths only; recent
    // lists are trimmed on write and can be cleared from the Showcase.
    "CREATE TABLE pinned_files (
        path      TEXT PRIMARY KEY,
        pinned_at INTEGER NOT NULL
    );
    CREATE TABLE recent_files (
        path    TEXT PRIMARY KEY,
        used_at INTEGER NOT NULL
    );
    CREATE INDEX recent_files_used_at ON recent_files(used_at);
    CREATE TABLE recent_folders (
        path      TEXT PRIMARY KEY,
        opened_at INTEGER NOT NULL
    );",
    // 5: the user's categories, as presets (one active). The built-in preset
    // is seeded from categories.default.json by `categories::ensure_seeded`.
    // `category_names` remembers custom folder names after a delete, for History.
    "CREATE TABLE category_presets (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL,
        builtin    INTEGER NOT NULL DEFAULT 0,
        active     INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
    );
    CREATE UNIQUE INDEX category_presets_one_active ON category_presets(active) WHERE active = 1;
    CREATE TABLE categories (
        preset_id   INTEGER NOT NULL REFERENCES category_presets(id) ON DELETE CASCADE,
        id          TEXT NOT NULL,
        position    INTEGER NOT NULL,
        method      TEXT NOT NULL CHECK (method IN ('vision','text','rule')),
        description TEXT NOT NULL DEFAULT '',
        kinds       TEXT NOT NULL DEFAULT '[]',
        folder_name TEXT,
        PRIMARY KEY (preset_id, id)
    ) WITHOUT ROWID;
    CREATE TABLE category_names (
        id   TEXT PRIMARY KEY,
        name TEXT NOT NULL
    ) WITHOUT ROWID;",
];

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database is from a newer Bowerly (schema {found}, this build knows {known})")]
    TooNew { found: u32, known: u32 },
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, DbError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        categories::ensure_seeded(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock can't leave SQLite inconsistent
        // (transactions roll back), so recover from poisoning.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn schema_version(&self) -> u32 {
        self.conn()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap_or(0)
    }
}

fn migrate(conn: &mut Connection) -> Result<(), DbError> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let known = MIGRATIONS.len() as u32;
    if current > known {
        return Err(DbError::TooNew {
            found: current,
            known,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as u32)?;
        tx.commit()?;
        log::info!("database migrated to schema {}", i + 1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once_and_uses_wal() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.db");
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as u32);
        let mode: String = db
            .conn()
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        drop(db);
        // Reopening is a no-op.
        assert_eq!(
            Db::open(&p).unwrap().schema_version(),
            MIGRATIONS.len() as u32
        );
    }

    #[test]
    fn refuses_newer_schema() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.db");
        Connection::open(&p)
            .unwrap()
            .pragma_update(None, "user_version", 999)
            .unwrap();
        assert!(matches!(
            Db::open(&p),
            Err(DbError::TooNew { found: 999, .. })
        ));
    }
}
