//! Model catalog (resources/models.json), install status and hardware-based
//! recommendation. The catalog is data, never hardcoded in logic.

use crate::error::{AppError, AppResult};
use crate::hardware::HardwareInfo;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CATALOG_JSON: &str = include_str!("../resources/models.json");
const GIB: u64 = 1024 * 1024 * 1024;
const MANIFEST: &str = "installed.json";
/// A model used from files elsewhere on the computer (picked by the user, e.g.
/// downloaded for another app). Bowerly reads them in place and never changes them.
const LINK: &str = "linked.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct License {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelFile {
    /// "model" | "mmproj"
    pub role: String,
    pub file_name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub family: String,
    pub params: String,
    pub quant: String,
    /// "lite" | "balanced" | "accurate"
    pub tier: String,
    /// 1..=5
    pub speed: u8,
    /// 1..=5
    pub accuracy: u8,
    #[serde(rename = "ramMinGB")]
    pub ram_min_gb: u64,
    #[serde(rename = "ramRecommendedGB")]
    pub ram_recommended_gb: u64,
    pub homepage: String,
    pub license: License,
    pub files: Vec<ModelFile>,
}

impl ModelEntry {
    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    pub fn file(&self, role: &str) -> Option<&ModelFile> {
        self.files.iter().find(|f| f.role == role)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    pub models: Vec<ModelEntry>,
}

impl Catalog {
    pub fn bundled() -> Self {
        Self::parse(CATALOG_JSON).expect("bundled models.json is valid (checked by tests)")
    }
    pub fn parse(json: &str) -> AppResult<Self> {
        let c: Catalog = serde_json::from_str(json)?;
        for m in &c.models {
            if m.file("model").is_none() || m.file("mmproj").is_none() {
                return Err(AppError::Invalid(format!(
                    "model {} needs model + mmproj files",
                    m.id
                )));
            }
        }
        Ok(c)
    }
    pub fn get(&self, id: &str) -> AppResult<&ModelEntry> {
        self.models
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| AppError::Invalid(format!("unknown model {id}")))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
// `rename_all` renames the variants; `rename_all_fields` their fields (`downloadedBytes`, as the UI reads it).
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum InstallState {
    NotInstalled,
    /// Some bytes are on disk from an interrupted download.
    Partial {
        downloaded_bytes: u64,
    },
    Installed,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    #[serde(flatten)]
    pub entry: ModelEntry,
    pub total_size: u64,
    pub install: InstallState,
    pub fits_ram: bool,
    pub fits_disk: bool,
    /// Set when the model is used from files outside Bowerly's folder.
    pub linked: Option<LinkedView>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedView {
    /// Where the main model file is.
    pub path: String,
    /// A linked file was moved, deleted or changed since it was checked.
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedFile {
    pub role: String,
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkBody {
    id: String,
    files: Vec<LinkedFile>,
    verified_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    pub models: Vec<ModelView>,
    pub recommended_id: Option<String>,
}

pub fn model_dir(models_root: &Path, id: &str) -> PathBuf {
    models_root.join(id)
}

pub fn part_path(final_path: &Path) -> PathBuf {
    let mut s = final_path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// The linked files of `m`, if it is used from elsewhere. A link that doesn't
/// name one absolute path for every role of the catalog entry is ignored.
pub fn read_link(models_root: &Path, m: &ModelEntry) -> Option<Vec<LinkedFile>> {
    let raw = std::fs::read(model_dir(models_root, &m.id).join(LINK)).ok()?;
    let body: LinkBody = serde_json::from_slice(&raw).ok()?;
    let complete = body.id == m.id
        && m.files.iter().all(|f| {
            body.files
                .iter()
                .any(|l| l.role == f.role && l.path.is_absolute() && l.sha256 == f.sha256)
        });
    complete.then_some(body.files)
}

/// Where the file of `role` is read from: the linked file, or Bowerly's own copy.
pub fn file_path(models_root: &Path, m: &ModelEntry, role: &str) -> Option<PathBuf> {
    let f = m.file(role)?;
    if let Some(links) = read_link(models_root, m) {
        return links.into_iter().find(|l| l.role == role).map(|l| l.path);
    }
    Some(model_dir(models_root, &m.id).join(&f.file_name))
}

/// Uses `files` (role → path, each already matched against the catalog's
/// SHA256) in place. Partial downloads of the model are removed first; the
/// linked files themselves are never touched.
pub fn write_link(
    models_root: &Path,
    m: &ModelEntry,
    files: &[(String, PathBuf)],
) -> AppResult<()> {
    let dir = model_dir(models_root, &m.id);
    // Already Bowerly's own files (e.g. copied into the models folder by hand):
    // record them as verified instead of linking the folder to itself.
    let own = files.iter().all(|(role, p)| {
        m.file(role)
            .is_some_and(|f| same_file(p, &dir.join(&f.file_name)))
    });
    if own {
        return write_manifest(models_root, m);
    }
    // Remove partial downloads, but never a file that is itself being linked.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if files.iter().any(|(_, f)| same_file(f, &p)) {
                continue;
            }
            if p.is_dir() {
                std::fs::remove_dir_all(&p)?;
            } else {
                std::fs::remove_file(&p)?;
            }
        }
    }
    std::fs::create_dir_all(&dir)?;
    let body = LinkBody {
        id: m.id.clone(),
        files: m
            .files
            .iter()
            .map(|f| {
                let path = files
                    .iter()
                    .find(|(role, _)| *role == f.role)
                    .map(|(_, p)| p.clone())
                    .ok_or_else(|| AppError::Invalid(format!("missing {} file", f.role)))?;
                Ok(LinkedFile {
                    role: f.role.clone(),
                    path,
                    sha256: f.sha256.clone(),
                })
            })
            .collect::<AppResult<_>>()?,
        verified_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let tmp = dir.join(format!("{LINK}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(&body)?)?;
    std::fs::rename(tmp, dir.join(LINK))?;
    Ok(())
}

/// Forgets linked files (before downloading the model instead).
pub fn clear_link(models_root: &Path, id: &str) -> AppResult<()> {
    match std::fs::remove_file(model_dir(models_root, id).join(LINK)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn linked_ok(m: &ModelEntry, links: &[LinkedFile]) -> bool {
    m.files.iter().all(|f| {
        links.iter().any(|l| {
            l.role == f.role
                && std::fs::metadata(&l.path).is_ok_and(|md| md.is_file() && md.len() == f.size)
        })
    })
}

pub fn install_state(models_root: &Path, m: &ModelEntry) -> InstallState {
    if let Some(links) = read_link(models_root, m) {
        return if linked_ok(m, &links) {
            InstallState::Installed
        } else {
            InstallState::NotInstalled
        };
    }
    let dir = model_dir(models_root, &m.id);
    let complete = dir.join(MANIFEST).is_file()
        && m.files.iter().all(|f| {
            std::fs::metadata(dir.join(&f.file_name))
                .map(|md| md.len() == f.size)
                .unwrap_or(false)
        });
    if complete {
        return InstallState::Installed;
    }
    let downloaded: u64 = m
        .files
        .iter()
        .map(|f| {
            let p = dir.join(&f.file_name);
            std::fs::metadata(&p)
                .or_else(|_| std::fs::metadata(part_path(&p)))
                .map(|md| md.len())
                .unwrap_or(0)
        })
        .sum();
    if downloaded > 0 {
        InstallState::Partial {
            downloaded_bytes: downloaded,
        }
    } else {
        InstallState::NotInstalled
    }
}

/// Written only after every file's SHA256 matched, so launches don't re-hash GBs.
pub fn write_manifest(models_root: &Path, m: &ModelEntry) -> AppResult<()> {
    let body = serde_json::json!({
        "id": m.id,
        "files": m.files.iter().map(|f| serde_json::json!({"fileName": f.file_name, "sha256": f.sha256})).collect::<Vec<_>>(),
        "verifiedAt": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    });
    std::fs::write(
        model_dir(models_root, &m.id).join(MANIFEST),
        serde_json::to_vec_pretty(&body)?,
    )?;
    Ok(())
}

pub fn delete_model(models_root: &Path, id: &str) -> AppResult<()> {
    // `id` comes from the catalog (validated by the caller), so this never escapes models_root.
    let dir = model_dir(models_root, id);
    // Linked files normally live elsewhere; one the user picked from inside this
    // folder still stays, as "Stop using" promises.
    let linked: Vec<PathBuf> = Catalog::bundled()
        .get(id)
        .ok()
        .and_then(|m| read_link(models_root, m))
        .map(|l| l.into_iter().map(|f| f.path).collect())
        .unwrap_or_default();
    if linked.iter().any(|p| p.starts_with(&dir)) {
        for e in std::fs::read_dir(&dir)?.flatten() {
            let p = e.path();
            if linked.iter().any(|l| same_file(l, &p)) {
                continue;
            }
            if p.is_dir() {
                std::fs::remove_dir_all(&p)?;
            } else {
                std::fs::remove_file(&p)?;
            }
        }
        return Ok(());
    }
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

/// Pick the most accurate model whose *recommended* RAM fits, and whose files fit
/// on disk (unless already installed). Without a usable GPU, avoid the heaviest tier
/// (CPU inference of 8B models is too slow for batch sorting). Falls back to the
/// smallest model that meets its minimum RAM.
pub fn recommend(models: &[ModelView], hw: &HardwareInfo) -> Option<String> {
    let has_gpu = hw.apple_silicon || hw.gpus.iter().any(|g| g.backend != "cpu");
    let ram = hw.total_ram_bytes;
    let ok_disk = |m: &ModelView| m.fits_disk || m.install == InstallState::Installed;
    models
        .iter()
        .filter(|m| ok_disk(m) && m.entry.ram_recommended_gb * GIB <= ram)
        .filter(|m| has_gpu || m.entry.tier != "accurate")
        .max_by_key(|m| (m.entry.accuracy, std::cmp::Reverse(m.total_size)))
        .or_else(|| {
            models
                .iter()
                .filter(|m| ok_disk(m) && m.fits_ram)
                .min_by_key(|m| m.total_size)
        })
        .map(|m| m.entry.id.clone())
}

pub fn catalog_view(catalog: &Catalog, models_root: &Path, hw: &HardwareInfo) -> CatalogView {
    let models: Vec<ModelView> = catalog
        .models
        .iter()
        .map(|m| {
            let install = install_state(models_root, m);
            let already = match install {
                InstallState::Installed => m.total_size(),
                InstallState::Partial { downloaded_bytes } => downloaded_bytes,
                InstallState::NotInstalled => 0,
            };
            // 5% headroom for filesystem overhead.
            let needed = (m.total_size() - already.min(m.total_size())) * 105 / 100;
            let linked = read_link(models_root, m).map(|links| LinkedView {
                path: links
                    .iter()
                    .find(|l| l.role == "model")
                    .map(|l| l.path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                missing: install != InstallState::Installed,
            });
            ModelView {
                linked,
                total_size: m.total_size(),
                fits_ram: m.ram_min_gb * GIB <= hw.total_ram_bytes,
                fits_disk: needed <= hw.free_disk_bytes,
                install,
                entry: m.clone(),
            }
        })
        .collect();
    let recommended_id = recommend(&models, hw);
    CatalogView {
        models,
        recommended_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::GpuInfo;

    fn hw(ram_gb: u64, disk_gb: u64, gpu: bool, apple: bool) -> HardwareInfo {
        HardwareInfo {
            os: "test".into(),
            arch: "test".into(),
            cpu_brand: "cpu".into(),
            cpu_cores: 8,
            total_ram_bytes: ram_gb * GIB,
            available_ram_bytes: ram_gb * GIB / 2,
            apple_silicon: apple,
            gpus: if gpu {
                vec![GpuInfo {
                    name: "gpu".into(),
                    vram_bytes: Some(8 * GIB),
                    backend: "vulkan".into(),
                }]
            } else {
                vec![]
            },
            free_disk_bytes: disk_gb * GIB,
        }
    }

    fn rec(h: &HardwareInfo) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        catalog_view(&Catalog::bundled(), dir.path(), h).recommended_id
    }

    #[test]
    fn bundled_catalog_is_valid() {
        let c = Catalog::bundled();
        assert!(c.models.len() >= 2);
        for m in &c.models {
            for f in &m.files {
                assert_eq!(f.sha256.len(), 64, "{} sha256", f.file_name);
                assert!(
                    f.url.starts_with("https://huggingface.co/"),
                    "{} url",
                    f.file_name
                );
                assert!(f.url.ends_with(&f.file_name));
                assert!(f.size > 0);
            }
            assert!(!m.license.id.is_empty());
        }
    }

    #[test]
    fn recommends_by_hardware() {
        assert_eq!(
            rec(&hw(32, 500, false, true)).as_deref(),
            Some("qwen3-vl-8b-q4km")
        );
        assert_eq!(
            rec(&hw(18, 500, false, true)).as_deref(),
            Some("qwen3-vl-4b-q4km")
        );
        assert_eq!(
            rec(&hw(32, 500, false, false)).as_deref(),
            Some("qwen3-vl-4b-q4km"),
            "no GPU → not 8B"
        );
        assert_eq!(
            rec(&hw(6, 500, true, false)).as_deref(),
            Some("qwen3-vl-2b-q4km")
        );
        assert_eq!(
            rec(&hw(5, 500, true, false)).as_deref(),
            Some("qwen3-vl-2b-q4km"),
            "fallback to min RAM"
        );
        assert_eq!(rec(&hw(2, 500, true, false)), None, "nothing fits");
        assert_eq!(rec(&hw(32, 1, true, true)), None, "no disk space");
    }

    #[test]
    fn install_state_transitions() {
        let dir = tempfile::tempdir().unwrap();
        let c = Catalog::bundled();
        let m = &c.models[0];
        assert_eq!(install_state(dir.path(), m), InstallState::NotInstalled);
        let md = model_dir(dir.path(), &m.id);
        std::fs::create_dir_all(&md).unwrap();
        std::fs::write(part_path(&md.join(&m.files[0].file_name)), vec![0u8; 10]).unwrap();
        assert_eq!(
            install_state(dir.path(), m),
            InstallState::Partial {
                downloaded_bytes: 10
            }
        );
        // Manifest alone is not enough: sizes must match.
        write_manifest(dir.path(), m).unwrap();
        assert!(matches!(
            install_state(dir.path(), m),
            InstallState::Partial { .. }
        ));
        delete_model(dir.path(), &m.id).unwrap();
        assert_eq!(install_state(dir.path(), m), InstallState::NotInstalled);
    }

    #[test]
    fn rejects_catalog_without_mmproj() {
        let bad = r#"{"models":[{"id":"x","name":"x","family":"f","params":"1B","quant":"q","tier":"lite","speed":1,"accuracy":1,"ramMinGB":1,"ramRecommendedGB":1,"homepage":"h","license":{"id":"MIT","name":"MIT","url":"u"},"files":[{"role":"model","fileName":"a","url":"u","sha256":"s","size":1}]}]}"#;
        assert!(Catalog::parse(bad).is_err());
    }

    #[test]
    fn install_state_serializes_as_the_ui_expects() {
        let json = serde_json::to_value(InstallState::Partial {
            downloaded_bytes: 7,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "state": "partial", "downloadedBytes": 7 })
        );
        assert_eq!(
            serde_json::to_value(InstallState::NotInstalled).unwrap(),
            serde_json::json!({ "state": "notInstalled" })
        );
    }
}
