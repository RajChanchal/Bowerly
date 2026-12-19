//! What Bowerly keeps in its app-data folder, how big it is, and "Reset app".
//!
//! A reset can't delete the database while it is open, so it is done in two
//! steps: `request_reset` leaves a marker, the app restarts, and
//! `apply_pending_reset` wipes the folder at the next launch, before the
//! settings or the database are opened.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

/// Left in the app-data folder by "Reset app"; acted on at the next launch.
pub const RESET_MARKER: &str = "reset.pending";
/// The only folder a reset may keep (downloaded models, if the user asks).
const MODELS_DIR: &str = "models";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirUsage {
    pub bytes: u64,
    pub files: u64,
}

/// Total size of the regular files under `dir`. Symlinks are not followed and
/// unreadable entries are skipped, so a missing folder is simply empty.
pub fn dir_usage(dir: &Path) -> DirUsage {
    let mut usage = DirUsage::default();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                usage.bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                usage.files += 1;
            }
        }
    }
    usage
}

/// Size of the database including its WAL and shared-memory files.
pub fn db_bytes(db_path: &Path) -> u64 {
    ["", "-wal", "-shm"]
        .iter()
        .filter_map(|suffix| {
            let mut p = db_path.as_os_str().to_owned();
            p.push(suffix);
            std::fs::metadata(Path::new(&p)).ok()
        })
        .map(|m| m.len())
        .sum()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResetRequest {
    pub keep_models: bool,
}

/// Leaves the marker that makes the next launch wipe the app-data folder.
pub fn request_reset(data_dir: &Path, req: ResetRequest) -> io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let tmp = data_dir.join(format!("{RESET_MARKER}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&req)?)?;
    std::fs::rename(&tmp, data_dir.join(RESET_MARKER))
}

/// If a reset was requested, deletes everything in `data_dir` (keeping
/// `models/` when asked) and returns what was asked. Must run before anything
/// in the folder is opened. The marker is removed last, so a crash midway
/// simply finishes the reset at the following launch.
pub fn apply_pending_reset(data_dir: &Path) -> io::Result<Option<ResetRequest>> {
    let marker = data_dir.join(RESET_MARKER);
    let Ok(bytes) = std::fs::read(&marker) else {
        return Ok(None);
    };
    // A damaged marker still means "reset", but the cautious kind: re-downloading
    // gigabytes of models is the one thing a user can't undo cheaply.
    let req = serde_json::from_slice(&bytes).unwrap_or(ResetRequest { keep_models: true });
    for e in std::fs::read_dir(data_dir)?.flatten() {
        let name = e.file_name();
        if name == RESET_MARKER || (req.keep_models && name == MODELS_DIR) {
            continue;
        }
        let path = e.path();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let res = if is_dir {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(err) = res {
            log::warn!(
                "reset: couldn't remove {}: {err}",
                crate::logging::path(&path)
            );
        }
    }
    std::fs::remove_file(&marker)?;
    Ok(Some(req))
}

/// Best effort: log files may still be open (Windows refuses to delete those).
pub fn clear_logs(log_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(log_dir) else {
        return;
    };
    for e in entries.flatten() {
        if e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(dir: &Path) {
        std::fs::create_dir_all(dir.join("models/qwen")).unwrap();
        std::fs::write(dir.join("models/qwen/model.gguf"), vec![0u8; 100]).unwrap();
        std::fs::create_dir_all(dir.join("thumbs")).unwrap();
        std::fs::write(dir.join("thumbs/a.jpg"), vec![0u8; 10]).unwrap();
        std::fs::write(dir.join("thumbs/b.jpg"), vec![0u8; 20]).unwrap();
        std::fs::write(dir.join("settings.json"), b"{}").unwrap();
        std::fs::write(dir.join("bowerly.db"), vec![0u8; 7]).unwrap();
        std::fs::write(dir.join("bowerly.db-wal"), vec![0u8; 3]).unwrap();
    }

    #[test]
    fn measures_folders_and_database() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        assert_eq!(
            dir_usage(&dir.path().join("thumbs")),
            DirUsage {
                bytes: 30,
                files: 2
            }
        );
        assert_eq!(dir_usage(&dir.path().join("models")).bytes, 100);
        assert_eq!(dir_usage(&dir.path().join("nope")), DirUsage::default());
        assert_eq!(db_bytes(&dir.path().join("bowerly.db")), 10);
    }

    #[test]
    fn no_marker_means_no_reset() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        assert_eq!(apply_pending_reset(dir.path()).unwrap(), None);
        assert!(dir.path().join("settings.json").exists());
    }

    #[test]
    fn reset_wipes_everything() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        request_reset(dir.path(), ResetRequest { keep_models: false }).unwrap();
        let req = apply_pending_reset(dir.path()).unwrap();
        assert_eq!(req, Some(ResetRequest { keep_models: false }));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn reset_can_keep_models() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        request_reset(dir.path(), ResetRequest { keep_models: true }).unwrap();
        apply_pending_reset(dir.path()).unwrap();
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("models")]);
        assert!(dir.path().join("models/qwen/model.gguf").exists());
    }

    #[test]
    fn damaged_marker_keeps_models() {
        let dir = tempfile::tempdir().unwrap();
        fill(dir.path());
        std::fs::write(dir.path().join(RESET_MARKER), b"garbage").unwrap();
        apply_pending_reset(dir.path()).unwrap();
        assert!(dir.path().join("models/qwen/model.gguf").exists());
        assert!(!dir.path().join("bowerly.db").exists());
        assert!(!dir.path().join(RESET_MARKER).exists());
    }
}
