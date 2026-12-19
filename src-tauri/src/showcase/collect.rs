//! The Showcase's lists that aren't one folder: what Bowerly sorted, pinned
//! files and recently used files. Each file is looked up on disk; files that
//! are gone are kept and marked missing, so nothing crashes on stale paths.

use crate::classify::kind::{FileKind, extension, kind_from_ext};
use crate::core::fsops::mtime_ms;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Sorted,
    Pinned,
    Recent,
}

/// One entry from the database, before looking at the disk.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub path: String,
    pub category: Option<String>,
    pub batch_id: Option<String>,
    /// Sorted, pinned or last used, ms since the Unix epoch.
    pub at: Option<i64>,
    /// Size and mtime the database knows, for files that are gone.
    pub size: u64,
    pub mtime_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectedFile {
    pub path_text: String,
    /// Shown as the tooltip and searched; here the full path.
    pub rel_path: String,
    pub name: String,
    pub ext: Option<String>,
    pub kind: FileKind,
    pub size: u64,
    pub modified_ms: Option<i64>,
    pub missing: bool,
    pub category: Option<String>,
    pub batch_id: Option<String>,
    pub at: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub files: Vec<CollectedFile>,
    pub truncated: bool,
}

/// Looks each entry up on disk. Returns the files and the canonical paths of
/// those that exist (the commands may then act on them).
pub fn resolve(entries: Vec<Entry>) -> (Vec<CollectedFile>, Vec<PathBuf>) {
    let mut canon = Vec::with_capacity(entries.len());
    let files = entries
        .into_iter()
        .map(|e| {
            let p = Path::new(&e.path);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| e.path.clone());
            let ext = extension(&name);
            let found = std::fs::canonicalize(p).ok().and_then(|c| {
                std::fs::metadata(&c)
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| (c, m))
            });
            let (missing, size, modified_ms) = match found {
                Some((c, m)) => {
                    canon.push(c);
                    (false, m.len(), mtime_ms(&m))
                }
                None => (true, e.size, e.mtime_ms),
            };
            CollectedFile {
                kind: kind_from_ext(ext.as_deref()),
                rel_path: e.path.clone(),
                path_text: e.path,
                name,
                ext,
                size,
                modified_ms,
                missing,
                category: e.category,
                batch_id: e.batch_id,
                at: e.at,
            }
        })
        .collect();
    (files, canon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_missing_files_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("a.jpg");
        std::fs::write(&here, b"abc").unwrap();
        let gone = dir.path().join("gone.pdf");
        let (files, canon) = resolve(vec![
            Entry {
                path: here.to_string_lossy().into(),
                ..Default::default()
            },
            Entry {
                path: gone.to_string_lossy().into(),
                size: 99,
                category: Some("Documents".into()),
                ..Default::default()
            },
        ]);
        assert!(!files[0].missing);
        assert_eq!(files[0].size, 3);
        assert_eq!(files[0].kind, FileKind::Image);
        assert!(files[1].missing);
        assert_eq!(files[1].size, 99);
        assert_eq!(files[1].kind, FileKind::Pdf);
        assert_eq!(canon.len(), 1);
    }
}
