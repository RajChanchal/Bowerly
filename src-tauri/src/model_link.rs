//! "Use a model already on this computer": match files the user picked (for
//! example a model downloaded for another app) against the catalog by SHA256,
//! so Bowerly can read them in place instead of downloading a second copy.
//!
//! File names don't matter, only the exact bytes do: the catalog pins every
//! file's SHA256, so a renamed copy works and a different build is refused.
//! Each model needs two files (the model and its vision projector); when the
//! user picks only one, the other is looked for next to it.

use crate::error::AppResult;
use crate::models::{Catalog, ModelEntry, ModelFile};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// Most directory entries looked at when searching next to a picked file.
const MAX_SIBLINGS: usize = 5000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "result"
)]
pub enum LinkOutcome {
    /// Every file of the model was found and verified.
    Linked { model_id: String },
    /// The files are this model's, but Bowerly already has its own copy, so
    /// nothing changed.
    AlreadyInstalled { model_id: String },
    /// One file of the model was verified; the other (`file_name`, as the
    /// catalog names it) wasn't next to it.
    NeedsPart {
        model_id: String,
        role: String,
        file_name: String,
    },
    /// A file has the size of a catalog file but different bytes: another
    /// build or version of the model, or a damaged copy.
    Mismatch { model_id: String },
    /// Nothing picked is a file Bowerly knows.
    NotRecognized,
}

/// The files of one model that matched, by role.
#[derive(Debug, Default)]
pub struct Found {
    pub model_id: String,
    pub files: Vec<(String, PathBuf)>,
}

pub type Hasher<'a> = dyn FnMut(&Path) -> std::io::Result<String> + 'a;

/// Works out which catalog model the picked files belong to. Hashes only files
/// whose size equals a catalog file's, so unrelated picks cost nothing.
pub fn find(
    catalog: &Catalog,
    picked: &[PathBuf],
    hash: &mut Hasher,
) -> (LinkOutcome, Option<Found>) {
    let mut st = State {
        catalog,
        hash,
        matched: HashMap::new(),
        mismatch: None,
    };

    for p in picked {
        st.check(p, &|_, _| true);
    }
    let State {
        matched, mismatch, ..
    } = &st;

    // The model with the most files found (ties: catalog order).
    let best = catalog
        .models
        .iter()
        .filter_map(|m| matched.get(&m.id).map(|r| (m, r.len())))
        .max_by_key(|(m, n)| {
            (
                *n,
                std::cmp::Reverse(catalog.models.iter().position(|x| x.id == m.id)),
            )
        })
        .map(|(m, _)| m);
    let Some(model) = best else {
        return match mismatch.clone() {
            Some(model_id) => (LinkOutcome::Mismatch { model_id }, None),
            None => (LinkOutcome::NotRecognized, None),
        };
    };

    // Look for the missing parts next to the files already found.
    let dirs: Vec<PathBuf> = {
        let mut d: Vec<PathBuf> = st.matched[&model.id]
            .iter()
            .filter_map(|(_, p)| p.parent().map(Path::to_path_buf))
            .chain(
                picked
                    .iter()
                    .filter_map(|p| p.parent().map(Path::to_path_buf)),
            )
            .collect();
        d.dedup();
        d
    };
    for f in &model.files {
        if st.matched[&model.id].iter().any(|(r, _)| *r == f.role) {
            continue;
        }
        'dirs: for dir in &dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for e in entries.flatten().take(MAX_SIBLINGS) {
                let p = e.path();
                let same_size = e
                    .metadata()
                    .is_ok_and(|md| md.is_file() && md.len() == f.size);
                if !same_size || picked.contains(&p) {
                    continue;
                }
                st.check(&p, &|m, mf| m.id == model.id && mf.role == f.role);
                if st.matched[&model.id].iter().any(|(r, _)| *r == f.role) {
                    break 'dirs;
                }
            }
        }
    }

    let files = st.matched.remove(&model.id).unwrap_or_default();
    match model
        .files
        .iter()
        .find(|f| !files.iter().any(|(r, _)| *r == f.role))
    {
        Some(missing) => (
            LinkOutcome::NeedsPart {
                model_id: model.id.clone(),
                role: missing.role.clone(),
                file_name: missing.file_name.clone(),
            },
            None,
        ),
        None => (
            LinkOutcome::Linked {
                model_id: model.id.clone(),
            },
            Some(Found {
                model_id: model.id.clone(),
                files,
            }),
        ),
    }
}

struct State<'c, 'h, 'a> {
    catalog: &'c Catalog,
    hash: &'h mut Hasher<'a>,
    /// Model id → (role, path) of files that matched.
    matched: HashMap<String, Vec<(String, PathBuf)>>,
    /// The first model a same-size file failed to match.
    mismatch: Option<String>,
}

impl State<'_, '_, '_> {
    /// Hashes `path` if it has the size of a catalog file that `wanted` accepts,
    /// and records the match (or the mismatch).
    fn check(&mut self, path: &Path, wanted: &dyn Fn(&ModelEntry, &ModelFile) -> bool) {
        let Ok(md) = std::fs::metadata(path) else {
            return;
        };
        if !md.is_file() {
            return;
        }
        let candidates: Vec<(&ModelEntry, &ModelFile)> = self
            .catalog
            .models
            .iter()
            .flat_map(|m| m.files.iter().map(move |f| (m, f)))
            .filter(|(m, f)| f.size == md.len() && wanted(m, f))
            .collect();
        if candidates.is_empty() {
            return;
        }
        let Ok(sum) = (self.hash)(path) else { return };
        match candidates
            .iter()
            .find(|(_, f)| f.sha256.eq_ignore_ascii_case(&sum))
        {
            Some((m, f)) => {
                let path = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                let roles = self.matched.entry(m.id.clone()).or_default();
                if !roles.iter().any(|(r, _)| *r == f.role) {
                    roles.push((f.role.clone(), path));
                }
            }
            None => {
                self.mismatch
                    .get_or_insert_with(|| candidates[0].0.id.clone());
            }
        }
    }
}

type CacheKey = (PathBuf, u64, Option<SystemTime>);

/// Hashes already computed this session, so picking the second file of a model
/// doesn't re-read the first (a few GB).
static HASHES: Mutex<Option<HashMap<CacheKey, String>>> = Mutex::new(None);

/// SHA256 of `path`, reporting (bytes read, file size) as it goes. Cached by
/// path, size and modification time.
pub fn sha256(path: &Path, progress: &mut dyn FnMut(u64, u64)) -> std::io::Result<String> {
    let md = std::fs::metadata(path)?;
    let key: CacheKey = (path.to_path_buf(), md.len(), md.modified().ok());
    if let Some(sum) = HASHES
        .lock()
        .expect("poisoned")
        .get_or_insert_default()
        .get(&key)
    {
        progress(md.len(), md.len());
        return Ok(sum.clone());
    }
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done, md.len());
    }
    let sum = hex::encode(hasher.finalize());
    HASHES
        .lock()
        .expect("poisoned")
        .get_or_insert_default()
        .insert(key, sum.clone());
    Ok(sum)
}

/// Records a complete model found by [`find`] as used from its files.
/// Returns false when Bowerly's own copy is already installed (nothing changes).
pub fn apply(catalog: &Catalog, models_root: &Path, found: &Found) -> AppResult<bool> {
    let model = catalog.get(&found.model_id)?;
    let own_copy = crate::models::install_state(models_root, model)
        == crate::models::InstallState::Installed
        && crate::models::read_link(models_root, model).is_none();
    if own_copy {
        return Ok(false);
    }
    crate::models::write_link(models_root, model, &found.files)?;
    log::info!(
        "model {} is used from files on this computer",
        found.model_id
    );
    Ok(true)
}

/// [`find`], then [`apply`] when the whole model was found.
pub fn link(
    catalog: &Catalog,
    models_root: &Path,
    picked: &[PathBuf],
    hash: &mut Hasher,
) -> AppResult<LinkOutcome> {
    let (outcome, found) = find(catalog, picked, hash);
    match &found {
        Some(found) if !apply(catalog, models_root, found)? => Ok(LinkOutcome::AlreadyInstalled {
            model_id: found.model_id.clone(),
        }),
        _ => Ok(outcome),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{self, InstallState};

    /// A catalog of two fake models whose files are small byte strings.
    fn catalog() -> Catalog {
        let file = |role: &str, name: &str, body: &[u8]| {
            serde_json::json!({
                "role": role, "fileName": name, "url": format!("https://huggingface.co/x/{name}"),
                "sha256": hex::encode(Sha256::digest(body)), "size": body.len(),
            })
        };
        let model = |id: &str, files: Vec<serde_json::Value>| {
            serde_json::json!({
                "id": id, "name": id, "family": "f", "params": "1B", "quant": "q", "tier": "lite",
                "speed": 1, "accuracy": 1, "ramMinGB": 1, "ramRecommendedGB": 1, "homepage": "h",
                "license": {"id": "MIT", "name": "MIT", "url": "u"}, "files": files,
            })
        };
        let json = serde_json::json!({ "models": [
            model("small", vec![file("model", "small.gguf", b"small-model"), file("mmproj", "mmproj-small.gguf", b"small-vision")]),
            model("big", vec![file("model", "big.gguf", b"big-model-bytes"), file("mmproj", "mmproj-big.gguf", b"big-vision-bytes")]),
        ]});
        Catalog::parse(&json.to_string()).unwrap()
    }

    fn hasher() -> impl FnMut(&Path) -> std::io::Result<String> {
        |p: &Path| sha256(p, &mut |_, _| {})
    }

    fn write(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn finds_the_vision_file_next_to_a_renamed_model() {
        let other_app = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        // Names differ from the catalog's: only the bytes count.
        let model = write(other_app.path(), "my-copy.gguf", b"small-model");
        write(other_app.path(), "projector.bin", b"small-vision");
        write(other_app.path(), "notes.txt", b"unrelated");
        let c = catalog();
        let out = link(&c, root.path(), std::slice::from_ref(&model), &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::Linked {
                model_id: "small".into()
            }
        );

        let m = c.get("small").unwrap();
        assert_eq!(
            models::install_state(root.path(), m),
            InstallState::Installed
        );
        let used = models::file_path(root.path(), m, "model").unwrap();
        assert_eq!(used, std::fs::canonicalize(&model).unwrap());
        assert!(model.exists(), "the user's file stays where it was");
    }

    #[test]
    fn asks_for_the_missing_part_and_accepts_it_later() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let model = write(a.path(), "big.gguf", b"big-model-bytes");
        let vision = write(b.path(), "v.gguf", b"big-vision-bytes");
        let c = catalog();
        let out = link(&c, root.path(), std::slice::from_ref(&model), &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::NeedsPart {
                model_id: "big".into(),
                role: "mmproj".into(),
                file_name: "mmproj-big.gguf".into()
            }
        );
        assert_eq!(
            models::install_state(root.path(), c.get("big").unwrap()),
            InstallState::NotInstalled
        );
        let out = link(&c, root.path(), &[model, vision], &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::Linked {
                model_id: "big".into()
            }
        );
    }

    #[test]
    fn refuses_other_builds_and_unknown_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let c = catalog();
        // Same size as small.gguf, different bytes.
        let other = write(dir.path(), "other.gguf", b"SMALL-MODEL");
        assert_eq!(
            link(&c, root.path(), &[other], &mut hasher()).unwrap(),
            LinkOutcome::Mismatch {
                model_id: "small".into()
            }
        );
        let unknown = write(dir.path(), "x.gguf", b"no catalog file is this long");
        let mut hashed = 0;
        let mut counting = |p: &Path| {
            hashed += 1;
            sha256(p, &mut |_, _| {})
        };
        assert_eq!(
            link(
                &c,
                root.path(),
                &[unknown, dir.path().to_path_buf()],
                &mut counting
            )
            .unwrap(),
            LinkOutcome::NotRecognized
        );
        assert_eq!(hashed, 0, "files of no catalog size are never read");
    }

    #[test]
    fn a_moved_file_makes_the_model_missing_and_deleting_keeps_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let model = write(dir.path(), "a.gguf", b"small-model");
        let vision = write(dir.path(), "b.gguf", b"small-vision");
        let c = catalog();
        let m = c.get("small").unwrap();
        link(
            &c,
            root.path(),
            &[model.clone(), vision.clone()],
            &mut hasher(),
        )
        .unwrap();

        std::fs::rename(&vision, dir.path().join("moved.gguf")).unwrap();
        assert_eq!(
            models::install_state(root.path(), m),
            InstallState::NotInstalled
        );
        let hw = crate::hardware::HardwareInfo {
            os: "test".into(),
            arch: "test".into(),
            cpu_brand: "cpu".into(),
            cpu_cores: 1,
            total_ram_bytes: 1 << 40,
            available_ram_bytes: 1 << 40,
            apple_silicon: false,
            gpus: vec![],
            free_disk_bytes: 1 << 40,
        };
        let view = models::catalog_view(&c, root.path(), &hw);
        let linked = view.models[0].linked.as_ref().unwrap();
        assert!(linked.missing);

        models::delete_model(root.path(), "small").unwrap();
        assert!(
            model.exists(),
            "forgetting a linked model never deletes the user's file"
        );
        assert!(models::read_link(root.path(), m).is_none());
    }

    #[test]
    fn a_model_bowerly_already_has_is_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let c = catalog();
        let m = c.get("small").unwrap();
        let dir = models::model_dir(root.path(), "small");
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir, "small.gguf", b"small-model");
        write(&dir, "mmproj-small.gguf", b"small-vision");
        models::write_manifest(root.path(), m).unwrap();
        let model = write(elsewhere.path(), "a.gguf", b"small-model");
        write(elsewhere.path(), "b.gguf", b"small-vision");
        let out = link(&c, root.path(), &[model], &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::AlreadyInstalled {
                model_id: "small".into()
            }
        );
        assert!(models::read_link(root.path(), m).is_none());
        assert!(dir.join("small.gguf").exists());
    }

    #[test]
    fn a_picked_file_inside_a_partial_download_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let c = catalog();
        let m = c.get("small").unwrap();
        let dir = models::model_dir(root.path(), "small");
        std::fs::create_dir_all(&dir).unwrap();
        // A finished model file under another name, plus a stale partial file.
        let model = write(&dir, "renamed.gguf", b"small-model");
        write(&dir, "mmproj-small.gguf.part", b"sm");
        let vision = write(elsewhere.path(), "v.gguf", b"small-vision");
        let out = link(&c, root.path(), &[model.clone(), vision], &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::Linked {
                model_id: "small".into()
            }
        );
        assert!(model.exists(), "the linked file is not cleaned up");
        assert!(
            !dir.join("mmproj-small.gguf.part").exists(),
            "partial downloads are"
        );
        assert_eq!(
            models::install_state(root.path(), m),
            InstallState::Installed
        );
    }

    #[test]
    fn files_copied_into_the_models_folder_are_adopted_not_linked() {
        let root = tempfile::tempdir().unwrap();
        let c = catalog();
        let m = c.get("small").unwrap();
        let dir = models::model_dir(root.path(), "small");
        std::fs::create_dir_all(&dir).unwrap();
        let model = write(&dir, "small.gguf", b"small-model");
        write(&dir, "mmproj-small.gguf", b"small-vision");
        assert_eq!(
            models::install_state(root.path(), m),
            InstallState::Partial {
                downloaded_bytes: 23
            }
        );
        let out = link(&c, root.path(), &[model], &mut hasher()).unwrap();
        assert_eq!(
            out,
            LinkOutcome::Linked {
                model_id: "small".into()
            }
        );
        assert_eq!(
            models::install_state(root.path(), m),
            InstallState::Installed
        );
        assert!(models::read_link(root.path(), m).is_none());
    }
}
