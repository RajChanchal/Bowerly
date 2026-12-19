//! Persistent user settings, stored as `settings.json` in the OS app-data dir.
//! Writes are atomic (temp file + rename) so a crash never leaves a torn file.

use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// BCP-47 code from the languages registry, `None` until the wizard sets it.
    pub language: Option<String>,
    /// "system" | "light" | "dark"
    pub theme: String,
    pub setup_complete: bool,
    /// "ask" | "duplicatesFolder" | "rename"
    pub duplicate_default: String,
    pub include_subfolders: bool,
    pub concurrency: u32,
    /// 0.0..=1.0; below this a file goes to Needs Review.
    pub confidence_threshold: f32,
    pub active_model_id: Option<String>,
    /// Language of the category folders Bowerly creates; `None` = the app's language.
    pub folder_language: Option<String>,
    /// "content" (read parts of files; sensitive ones go to the Sensitive
    /// folder) | "metadataOnly" (never read contents) | "skipSensitive"
    /// (as "content", but sensitive files are left where they are).
    pub privacy_mode: String,
    /// Type categories (images, pdfs, documents, spreadsheets, presentations)
    /// whose files are sorted by type, without their contents being read.
    pub never_read_categories: Vec<String>,
    /// Never touched by a sort: absolute paths (a file, or a folder and all
    /// inside it) or name patterns with `*` / `?` (e.g. `*.kdbx`, `Taxes`).
    pub excluded: Vec<String>,
    /// Write file names and paths into the log files (troubleshooting only).
    pub log_file_paths: bool,
}

pub const PRIVACY_MODES: &[&str] = &["content", "metadataOnly", "skipSensitive"];
/// Categories that may be marked "never read contents".
pub const READABLE_TYPE_CATEGORIES: &[&str] = &[
    "images",
    "pdfs",
    "documents",
    "spreadsheets",
    "presentations",
];
const MAX_EXCLUDED: usize = 200;

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            theme: "system".into(),
            setup_complete: false,
            duplicate_default: "ask".into(),
            include_subfolders: false,
            concurrency: 2,
            confidence_threshold: 0.55,
            active_model_id: None,
            folder_language: None,
            privacy_mode: "content".into(),
            never_read_categories: vec![],
            excluded: vec![],
            log_file_paths: false,
        }
    }
}

impl Settings {
    /// Clamp values a hand-edited file could have broken.
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        if !matches!(
            self.duplicate_default.as_str(),
            "ask" | "duplicatesFolder" | "rename"
        ) {
            self.duplicate_default = "ask".into();
        }
        // A language code is short ASCII; anything else came from a broken file.
        let bad_lang = |l: &String| {
            l.is_empty()
                || l.len() > 16
                || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        if self.folder_language.as_ref().is_some_and(bad_lang) {
            self.folder_language = None;
        }
        if !PRIVACY_MODES.contains(&self.privacy_mode.as_str()) {
            self.privacy_mode = "content".into();
        }
        self.never_read_categories
            .retain(|c| READABLE_TYPE_CATEGORIES.contains(&c.as_str()));
        self.never_read_categories.sort();
        self.never_read_categories.dedup();
        let mut seen = std::collections::HashSet::new();
        self.excluded = std::mem::take(&mut self.excluded)
            .into_iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty() && e.len() <= 1024 && seen.insert(e.clone()))
            .take(MAX_EXCLUDED)
            .collect();
        self.concurrency = self.concurrency.clamp(1, 16);
        self.confidence_threshold = self.confidence_threshold.clamp(0.0, 1.0);
        self
    }
}

pub struct SettingsStore {
    path: PathBuf,
    inner: Mutex<Settings>,
}

impl SettingsStore {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("settings.json");
        let settings = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .unwrap_or_default()
            .sanitized();
        Self {
            path,
            inner: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.inner.lock().expect("settings poisoned").clone()
    }

    pub fn set(&self, next: Settings) -> AppResult<Settings> {
        let next = next.sanitized();
        write_atomic(&self.path, &serde_json::to_vec_pretty(&next)?)?;
        crate::logging::set_log_paths(next.log_file_paths);
        *self.inner.lock().expect("settings poisoned") = next.clone();
        Ok(next)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let s = SettingsStore::load(dir.path());
        assert_eq!(s.get(), Settings::default());
    }

    #[test]
    fn roundtrip_and_sanitize() {
        let dir = tempfile::tempdir().unwrap();
        let s = SettingsStore::load(dir.path());
        let mut next = s.get();
        next.language = Some("sd".into());
        next.theme = "neon".into();
        next.concurrency = 99;
        next.privacy_mode = "everything".into();
        next.never_read_categories = vec!["pdfs".into(), "videos".into(), "pdfs".into()];
        next.excluded = vec![" *.kdbx ".into(), "".into(), "*.kdbx".into()];
        s.set(next).unwrap();
        let reloaded = SettingsStore::load(dir.path()).get();
        assert_eq!(reloaded.language.as_deref(), Some("sd"));
        assert_eq!(reloaded.theme, "system");
        assert_eq!(reloaded.concurrency, 16);
        assert_eq!(reloaded.privacy_mode, "content");
        assert_eq!(reloaded.never_read_categories, vec!["pdfs".to_string()]);
        assert_eq!(reloaded.excluded, vec!["*.kdbx".to_string()]);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), b"{not json").unwrap();
        assert_eq!(SettingsStore::load(dir.path()).get(), Settings::default());
    }
}
