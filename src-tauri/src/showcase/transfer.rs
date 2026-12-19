//! Moving or copying files picked in the Showcase into a folder the user chose.
//!
//! Never overwrites: a name already in the destination (or already planned)
//! gets a number (`photo-01.jpg`). Moves go through the same intent-logged
//! mover as sorting, so they show up in History and can be undone. Copies
//! leave the originals untouched, are verified by hash, and aren't recorded.

use crate::classify::kind::{extension, kind_from_ext};
use crate::core::fsops;
use crate::core::mover::{MoveFailure, MoveMeta, Progress};
use crate::core::naming;
use crate::core::planner::{DuplicateAction, PlannedMove};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The category recorded in History for Showcase moves.
pub const CATEGORY: &str = "showcase";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Move,
    Copy,
}

#[derive(Debug, Default)]
pub struct TransferPlan {
    pub items: Vec<PlannedMove>,
    /// Ids of files that are already in the destination folder.
    pub already_there: Vec<u32>,
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Final names in `dest` for each `(id, path)`. `dest` must exist.
pub fn plan(dest: &Path, picked: &[(u32, PathBuf)]) -> std::io::Result<TransferPlan> {
    let mut taken: HashSet<String> = std::fs::read_dir(dest)?
        .filter_map(|e| e.ok())
        .map(|e| naming::key(&e.file_name().to_string_lossy()))
        .collect();
    let dest_canon = canon(dest);
    let mut out = TransferPlan::default();
    for (id, from) in picked {
        let Some(name) = from.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if from
            .parent()
            .is_some_and(|p| p == dest || canon(p) == dest_canon)
        {
            out.already_there.push(*id);
            continue;
        }
        let mut final_name = name.clone();
        let mut n = 0;
        while taken.contains(&naming::key(&final_name)) {
            n += 1;
            final_name = naming::numbered(&name, n);
        }
        taken.insert(naming::key(&final_name));
        out.items.push(PlannedMove {
            id: *id,
            from: from.clone(),
            to: dest.join(&final_name),
            final_name,
            category: CATEGORY.into(),
            action: if n > 0 {
                DuplicateAction::Renamed
            } else {
                DuplicateAction::None
            },
        });
    }
    Ok(out)
}

/// Size, type and BLAKE3 hash of each planned file (needed to verify copies
/// and for History). Files that can't be read are returned as failures.
pub fn prepare(
    items: &[PlannedMove],
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u32, &str),
) -> (HashMap<u32, MoveMeta>, Vec<MoveFailure>) {
    let mut meta = HashMap::with_capacity(items.len());
    let mut failures = vec![];
    for (i, m) in items.iter().enumerate() {
        if cancelled() {
            break;
        }
        progress(i as u32, &m.final_name);
        let read = std::fs::metadata(&m.from).and_then(|md| {
            if md.is_file() {
                Ok((md.len(), crate::scan::hash_file(&m.from)?))
            } else {
                Err(std::io::ErrorKind::NotFound.into())
            }
        });
        match read {
            Ok((size, hash)) => {
                let ext = extension(&m.final_name);
                meta.insert(
                    m.id,
                    MoveMeta {
                        kind: kind_from_ext(ext.as_deref()).as_str().into(),
                        ext,
                        size,
                        hash,
                        confidence: None,
                    },
                );
            }
            Err(e) => failures.push(MoveFailure {
                id: m.id,
                name: m.final_name.clone(),
                code: match e.kind() {
                    std::io::ErrorKind::PermissionDenied => "permission",
                    std::io::ErrorKind::NotFound => "missing",
                    _ => "io",
                }
                .into(),
            }),
        }
    }
    (meta, failures)
}

#[derive(Debug, Default)]
pub struct CopyOutcome {
    pub copied: u32,
    pub failures: Vec<MoveFailure>,
    pub cancelled: bool,
}

/// Copies each prepared file into its planned place (never replacing anything).
pub fn copy_all(
    items: &[PlannedMove],
    meta: &HashMap<u32, MoveMeta>,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Progress),
) -> CopyOutcome {
    let mut out = CopyOutcome::default();
    let mut p = Progress {
        total: items.len() as u32,
        ..Default::default()
    };
    for m in items {
        let Some(info) = meta.get(&m.id) else {
            continue;
        };
        if cancelled() {
            out.cancelled = true;
            break;
        }
        p.current = Some(m.final_name.clone());
        progress(&p);
        match fsops::copy_verified(&m.from, &m.to, &info.hash) {
            Ok(()) => {
                out.copied += 1;
                p.moved += 1;
            }
            Err(e) => {
                p.failed += 1;
                out.failures.push(MoveFailure {
                    id: m.id,
                    name: m.final_name.clone(),
                    code: match e.kind() {
                        std::io::ErrorKind::AlreadyExists => "destinationExists",
                        std::io::ErrorKind::NotFound => "missing",
                        std::io::ErrorKind::PermissionDenied => "permission",
                        _ => "io",
                    }
                    .into(),
                });
            }
        }
        p.done += 1;
    }
    p.current = None;
    progress(&p);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn numbers_names_taken_on_disk_or_in_the_plan() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("out");
        write(&dest.join("a.jpg"), "old");
        write(&d.path().join("x/a.jpg"), "1");
        write(&d.path().join("y/A.jpg"), "2");
        write(&d.path().join("y/b.jpg"), "3");
        write(&dest.join("c.jpg"), "4");
        let picked = vec![
            (1, d.path().join("x/a.jpg")),
            (2, d.path().join("y/A.jpg")),
            (3, d.path().join("y/b.jpg")),
            (4, dest.join("c.jpg")),
        ];
        let p = plan(&dest, &picked).unwrap();
        let names: Vec<_> = p.items.iter().map(|m| m.final_name.as_str()).collect();
        assert_eq!(names, ["a-01.jpg", "A-02.jpg", "b.jpg"]);
        assert_eq!(p.items[0].action, DuplicateAction::Renamed);
        assert_eq!(p.items[2].action, DuplicateAction::None);
        assert_eq!(p.already_there, [4]);
    }

    #[test]
    fn copies_without_touching_originals() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("out");
        std::fs::create_dir(&dest).unwrap();
        let src = d.path().join("in/p.jpg");
        write(&src, "photo");
        let gone = d.path().join("in/gone.jpg");
        let p = plan(&dest, &[(1, src.clone()), (2, gone)]).unwrap();
        let (meta, failed) = prepare(&p.items, &|| false, &mut |_, _| {});
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].code, "missing");
        let out = copy_all(&p.items, &meta, &|| false, &mut |_| {});
        assert_eq!(out.copied, 1);
        assert!(src.is_file());
        assert_eq!(
            std::fs::read_to_string(dest.join("p.jpg")).unwrap(),
            "photo"
        );
    }
}
