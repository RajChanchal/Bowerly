//! The category set a sort runs with. Defaults ship in
//! `resources/categories.default.json`; user-edited sets (Categories page)
//! will use the same shape.

use super::kind::FileKind;
use crate::inference::{CategorySpec, Task, TaskKind, prompt};
use serde::{Deserialize, Serialize};

/// Files the model is unsure about, or can't read, land here.
pub const NEEDS_REVIEW: &str = "needs_review";

/// Files that look like they hold passwords or keys (rule-based, no AI).
pub const SENSITIVE: &str = "sensitive";

/// In "sort by file type" mode, images that look like screenshots go here.
pub const SCREENSHOTS: &str = "screenshots";

/// Bump when prompts/routing change in a way that should invalidate cached answers.
/// 2: the sensitive-content pre-check runs before the AI (older answers skipped it).
pub const PROMPT_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Vision,
    Text,
    Rule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub method: Method,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub kinds: Vec<FileKind>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategorySet {
    pub categories: Vec<Category>,
}

const DEFAULT_JSON: &str = include_str!("../../resources/categories.default.json");

impl CategorySet {
    pub fn bundled_default() -> Self {
        let set: CategorySet =
            serde_json::from_str(DEFAULT_JSON).expect("bundled categories.default.json is valid");
        set.validate().expect("bundled categories are valid");
        set
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for c in &self.categories {
            if c.id == NEEDS_REVIEW {
                return Err(format!("{NEEDS_REVIEW} is reserved"));
            }
            if !seen.insert(c.id.as_str()) {
                return Err(format!("duplicate category id {}", c.id));
            }
            if c.method != Method::Rule && c.description.trim().is_empty() {
                return Err(format!("category {} needs an English description", c.id));
            }
        }
        for kind in [TaskKind::Image, TaskKind::Document] {
            prompt::validate(&self.task(kind, vec![])).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn specs(&self, method: Method) -> Vec<CategorySpec> {
        self.categories
            .iter()
            .filter(|c| c.method == method)
            .map(|c| CategorySpec {
                id: c.id.clone(),
                description: c.description.clone(),
            })
            .collect()
    }

    pub fn task(&self, kind: TaskKind, hints: Vec<String>) -> Task {
        let method = match kind {
            TaskKind::Image => Method::Vision,
            TaskKind::Document => Method::Text,
        };
        Task {
            kind,
            categories: self.specs(method),
            hints,
        }
    }

    /// The rule category for a non-AI kind; unmatched kinds go to the last
    /// rule category that lists `other`, else Needs Review.
    pub fn rule_category(&self, kind: FileKind) -> &str {
        let rules = || self.categories.iter().filter(|c| c.method == Method::Rule);
        rules()
            .find(|c| c.kinds.contains(&kind))
            .or_else(|| rules().find(|c| c.kinds.contains(&FileKind::Other)))
            .map(|c| c.id.as_str())
            .unwrap_or(NEEDS_REVIEW)
    }

    /// The category when sorting by file type only (no AI): screenshots by
    /// the cheap heuristics, everything else by its kind.
    pub fn type_category(&self, kind: FileKind, likely_screenshot: bool) -> &str {
        if kind == FileKind::Image
            && likely_screenshot
            && self
                .categories
                .iter()
                .any(|c| c.id == SCREENSHOTS && c.method == Method::Rule)
        {
            return SCREENSHOTS;
        }
        self.rule_category(kind)
    }

    /// Identifies what the model was asked, for the classification cache:
    /// any change to ids, descriptions or prompts gives a new hash.
    pub fn ai_hash(&self) -> String {
        let mut h = blake3::Hasher::new();
        h.update(&PROMPT_VERSION.to_le_bytes());
        for c in self.categories.iter().filter(|c| c.method != Method::Rule) {
            h.update(
                format!("{:?}\u{1f}{}\u{1f}{}\u{1e}", c.method, c.id, c.description).as_bytes(),
            );
        }
        h.finalize().to_hex()[..16].to_string()
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.categories
            .iter()
            .map(|c| c.id.as_str())
            .chain(std::iter::once(NEEDS_REVIEW))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_set_is_valid_and_routes_rules() {
        let set = CategorySet::bundled_default();
        assert_eq!(set.rule_category(FileKind::Video), "videos");
        assert_eq!(set.rule_category(FileKind::Other), "other_files");
        assert_eq!(set.task(TaskKind::Image, vec![]).categories.len(), 3);
        assert!(
            set.task(TaskKind::Document, vec![])
                .categories
                .iter()
                .any(|c| c.id == "invoices_receipts")
        );
        assert!(set.ids().any(|i| i == NEEDS_REVIEW));
    }

    #[test]
    fn type_only_mode_has_a_folder_for_every_kind() {
        let set = CategorySet::bundled_default();
        assert_eq!(set.type_category(FileKind::Image, false), "images");
        assert_eq!(set.type_category(FileKind::Image, true), SCREENSHOTS);
        assert_eq!(set.type_category(FileKind::Pdf, false), "pdfs");
        assert_eq!(
            set.type_category(FileKind::Spreadsheet, false),
            "spreadsheets"
        );
        assert_eq!(set.type_category(FileKind::Video, true), "videos");
    }

    #[test]
    fn hash_changes_with_descriptions_only_for_ai_categories() {
        let a = CategorySet::bundled_default();
        let mut b = a.clone();
        b.categories
            .iter_mut()
            .find(|c| c.id == "videos")
            .unwrap()
            .kinds
            .push(FileKind::Audio);
        assert_eq!(
            a.ai_hash(),
            b.ai_hash(),
            "rule edits don't invalidate AI answers"
        );
        b.categories[0].description.push_str(" Also selfies.");
        assert_ne!(a.ai_hash(), b.ai_hash());
    }

    #[test]
    fn rejects_bad_sets() {
        let mut s = CategorySet::bundled_default();
        s.categories[1].id = s.categories[0].id.clone();
        assert!(s.validate().is_err());
        let mut s = CategorySet::bundled_default();
        s.categories[0].id = NEEDS_REVIEW.into();
        assert!(s.validate().is_err());
    }
}
