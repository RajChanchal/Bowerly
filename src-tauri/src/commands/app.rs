use crate::models::{self, Catalog, InstallState, License};
use crate::paths::AppPaths;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub arch: String,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
    }
}

/// One downloadable model as listed under About → Third-party licenses.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelLicense {
    pub id: String,
    pub name: String,
    pub homepage: String,
    pub license: License,
    pub installed: bool,
}

/// Licenses of every model Bowerly can download (the AI models and the face
/// finder), marking the ones on this device.
#[tauri::command]
pub fn third_party_models(paths: State<'_, AppPaths>) -> Vec<ModelLicense> {
    Catalog::bundled()
        .models
        .into_iter()
        .chain(std::iter::once(crate::faces::pack()))
        .map(|m| ModelLicense {
            installed: models::install_state(&paths.models_dir, &m) == InstallState::Installed,
            id: m.id,
            name: m.name,
            homepage: m.homepage,
            license: m.license,
        })
        .collect()
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PathKind {
    Directory,
    File,
    Missing,
}

/// Classifies a path dropped or picked by the user. Read-only; follows symlinks.
#[tauri::command]
pub fn path_kind(path: String) -> PathKind {
    match std::fs::metadata(&path) {
        Ok(m) if m.is_dir() => PathKind::Directory,
        Ok(_) => PathKind::File,
        Err(_) => PathKind::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(
            path_kind(dir.path().to_string_lossy().into()),
            PathKind::Directory
        );
        assert_eq!(path_kind(file.to_string_lossy().into()), PathKind::File);
        assert_eq!(
            path_kind(dir.path().join("nope").to_string_lossy().into()),
            PathKind::Missing
        );
    }
}
