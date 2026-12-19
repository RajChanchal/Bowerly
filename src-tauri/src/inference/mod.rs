//! Local inference. Everything runs in-process through llama.cpp (no server,
//! no port, no network). The engine owns the model on a dedicated thread;
//! callers talk to it through [`EngineHandle`].

pub mod engine;
pub mod prompt;
pub mod selftest;
pub mod state;

use serde::Serialize;

/// A category the model may choose, described in plain English.
/// Prompts are ALWAYS English (best accuracy), whatever the UI language.
#[derive(Debug, Clone, PartialEq)]
pub struct CategorySpec {
    /// Stable slug: lowercase ASCII letters, digits and `_` (validated).
    pub id: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Image,
    Document,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub kind: TaskKind,
    pub categories: Vec<CategorySpec>,
    /// Extra English hints for the model, e.g. "Filename looks like a screenshot".
    pub hints: Vec<String>,
}

pub enum Input {
    /// RGB8, already downscaled (see [`prepare_image`]).
    Image(image::RgbImage),
    /// Extracted document text (already truncated by the caller).
    Text { file_name: String, text: String },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub category: String,
    /// Final confidence 0..1 (blend of token probability and self-report).
    pub confidence: f32,
    /// Probability the model assigned to the chosen category's tokens,
    /// renormalised over grammar-valid tokens.
    pub token_prob: f32,
    pub self_reported: f32,
    pub elapsed_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum InferenceError {
    #[error("model failed to load: {0}")]
    Load(String),
    #[error("inference failed: {0}")]
    Run(String),
    #[error("model output could not be parsed: {0}")]
    Parse(String),
    #[error("invalid task: {0}")]
    InvalidTask(String),
    #[error("inference engine is not running")]
    Stopped,
}

impl InferenceError {
    /// The error without its payload, for logs: a parse error carries the
    /// model's raw output, which can echo the file's text.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Load(_) => "model load failed",
            Self::Run(_) => "inference failed",
            Self::Parse(_) => "unparseable model output",
            Self::InvalidTask(_) => "invalid task",
            Self::Stopped => "engine stopped",
        }
    }
}

/// Longest image side fed to the vision encoder. Bigger only costs time.
pub const MAX_IMAGE_SIDE: u32 = 768;

/// Downscales (never upscales) to fit MAX_IMAGE_SIDE, converting to RGB8.
pub fn prepare_image(img: &image::DynamicImage) -> image::RgbImage {
    let (w, h) = (img.width(), img.height());
    let img = if w.max(h) > MAX_IMAGE_SIDE {
        img.resize(
            MAX_IMAGE_SIDE,
            MAX_IMAGE_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    };
    img.to_rgb8()
}

/// Weight of the token probability vs. the model's self-reported number.
/// Small models' self-reports are poorly calibrated, so we lean on logits.
const TOKEN_PROB_WEIGHT: f32 = 0.7;

pub fn blend_confidence(token_prob: f32, self_reported: f32) -> f32 {
    (TOKEN_PROB_WEIGHT * token_prob + (1.0 - TOKEN_PROB_WEIGHT) * self_reported).clamp(0.0, 1.0)
}

pub use engine::{EngineHandle, EngineOptions, LoadInfo};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscales_only_large_images() {
        let big = image::DynamicImage::new_rgb8(2000, 1000);
        let out = prepare_image(&big);
        assert_eq!((out.width(), out.height()), (768, 384));
        let small = image::DynamicImage::new_rgba8(300, 200);
        let out = prepare_image(&small);
        assert_eq!((out.width(), out.height()), (300, 200));
    }

    #[test]
    fn blends_and_clamps() {
        assert!((blend_confidence(1.0, 0.0) - 0.7).abs() < 1e-6);
        assert!((blend_confidence(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(blend_confidence(2.0, 2.0), 1.0);
    }
}
