//! Listing files for the Showcase. Read-only.

use crate::scan::{self, RootRefusal, ScanOptions, ScannedFile};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// More than this and the grid stops being useful; the UI says so.
pub const MAX_FILES: usize = 200_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub root: String,
    pub files: Vec<ScannedFile>,
    pub truncated: bool,
}

/// Lists `root` (and, if asked, its subfolders, including folders an earlier
/// sort created). Unlike sorting, the home folder itself may be browsed
/// without subfolders, since nothing is changed.
pub fn list_folder(
    root: &Path,
    recursive: bool,
    home: Option<&Path>,
    app_data: &Path,
) -> Result<Listing, RootRefusal> {
    let root: PathBuf = match scan::guard_root(root, home, app_data) {
        Ok(p) => p,
        Err(RootRefusal::HomeFolder) if !recursive => {
            std::fs::canonicalize(root).map_err(|_| RootRefusal::NotFound)?
        }
        Err(e) => return Err(e),
    };
    let opts = ScanOptions {
        include_subfolders: recursive,
        sorted_folder_names: vec![],
        settle_time: Duration::ZERO,
        skip_in_use: false,
        excluded: Default::default(),
    };
    let mut files = scan::scan(&root, &opts).files;
    let truncated = files.len() > MAX_FILES;
    files.truncate(MAX_FILES);
    Ok(Listing {
        root: root.to_string_lossy().into_owned(),
        files,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_recursively_including_category_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("Images")).unwrap();
        std::fs::write(root.join("a.jpg"), b"x").unwrap();
        std::fs::write(root.join("Images/b.png"), b"y").unwrap();
        std::fs::write(root.join(".hidden"), b"z").unwrap();
        let data = tempfile::tempdir().unwrap();

        let flat = list_folder(root, false, None, data.path()).unwrap();
        assert_eq!(flat.files.len(), 1);
        let deep = list_folder(root, true, None, data.path()).unwrap();
        let mut names: Vec<_> = deep.files.iter().map(|f| f.rel_path.clone()).collect();
        names.sort();
        assert_eq!(names, ["Images/b.png", "a.jpg"]);
        assert!(deep.files.iter().all(|f| f.modified_ms.is_some()));
    }
}
