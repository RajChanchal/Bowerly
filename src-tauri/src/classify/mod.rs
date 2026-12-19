//! Classification router: decides HOW each file is classified and returns
//! the proposed category.
//!
//! image                         → vision model (+ screenshot hints)
//! pdf/document/sheet/slides     → extracted text → same model, text-only
//! everything else               → extension rules, no AI
//! low confidence / unreadable   → Needs Review
//! looks like passwords/keys     → Sensitive (or left in place), no AI
//! password-protected            → by file type, never opened further
//!
//! Extracted text and decoded images live only in memory, for one file's
//! classification; the cache keeps the category, confidence and content hash.

pub mod categories;
pub mod kind;
pub mod screenshot;
pub mod sensitive;

use crate::db::{Db, cache::CachedAnswer};
use crate::extract::{self, Extracted};
use crate::inference::{self, Classification, EngineHandle, InferenceError, Input, Task, TaskKind};
use crate::scan::{self, ScannedFile, SkipReason};
use categories::{CategorySet, Method, NEEDS_REVIEW, SENSITIVE};
use kind::FileKind;
use serde::Serialize;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// Anything that can answer a classification task. The real one wraps the
/// llama.cpp engine; tests use a mock.
pub trait Classifier: Send + Sync + 'static {
    fn model_id(&self) -> &str;
    fn classify(
        &self,
        task: Task,
        input: Input,
    ) -> impl Future<Output = Result<Classification, InferenceError>> + Send;
}

pub struct EngineClassifier {
    pub engine: Arc<EngineHandle>,
    pub model_id: String,
}

impl Classifier for EngineClassifier {
    fn model_id(&self) -> &str {
        &self.model_id
    }
    fn classify(
        &self,
        task: Task,
        input: Input,
    ) -> impl Future<Output = Result<Classification, InferenceError>> + Send {
        let engine = self.engine.clone();
        async move { engine.classify(task, input).await }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReviewReason {
    LowConfidence,
    /// Scanned/image-only document or empty file.
    NoText,
    /// Password-protected: sorted by file type, contents never read.
    Encrypted,
    /// Looks like it holds passwords or keys: routed by rule, never sent to the AI.
    Sensitive,
    /// A document format we can't read yet (legacy .doc, iWork).
    Unsupported,
    TooLarge,
    /// The image could not be decoded.
    Unreadable,
    /// The model failed on this file.
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzedFile {
    pub id: u32,
    pub path: String,
    pub rel_path: String,
    pub name: String,
    pub ext: Option<String>,
    pub kind: FileKind,
    pub size: u64,
    pub hash: String,
    pub method: Method,
    /// What the model chose (before the confidence threshold).
    pub ai_category: Option<String>,
    pub confidence: Option<f32>,
    /// Proposed destination category (after the threshold).
    pub category: String,
    pub review_reason: Option<ReviewReason>,
    pub cached: bool,
    pub likely_screenshot: bool,
    pub elapsed_ms: u64,
}

/// The file currently in front of the model (for the live view).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentFile {
    pub id: u32,
    pub name: String,
    pub rel_path: String,
    pub kind: FileKind,
    /// Small JPEG data URL for images.
    pub thumb: Option<String>,
}

pub struct AnalyzeCtx<C: Classifier> {
    pub set: Arc<CategorySet>,
    pub set_hash: String,
    pub classifier: Arc<C>,
    pub cache: Option<Arc<Db>>,
    /// Below this, the file goes to Needs Review.
    pub threshold: f32,
    /// False = "sort by file type": no model, every file by its kind.
    pub use_ai: bool,
    pub privacy: PrivacyOpts,
}

/// Settings → Privacy, as the classifier needs it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PrivacyMode {
    /// Read parts of files; sensitive files go to the Sensitive folder.
    #[default]
    Content,
    /// Never read file contents: sort by file type and name.
    MetadataOnly,
    /// As `Content`, but sensitive files are left where they are.
    SkipSensitive,
}

impl PrivacyMode {
    pub fn from_setting(s: &str) -> Self {
        match s {
            "metadataOnly" => Self::MetadataOnly,
            "skipSensitive" => Self::SkipSensitive,
            _ => Self::Content,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PrivacyOpts {
    pub mode: PrivacyMode,
    /// Type categories (e.g. "pdfs") whose files are never opened.
    pub never_read: Vec<String>,
}

impl PrivacyOpts {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Self {
            mode: PrivacyMode::from_setting(&s.privacy_mode),
            never_read: s.never_read_categories.clone(),
        }
    }
}

enum Prepared {
    Ready {
        task: Task,
        input: Input,
        thumb: Option<String>,
        likely_screenshot: bool,
    },
    Review(ReviewReason, bool),
    /// Sort by file type without reading further (password-protected).
    ByType(ReviewReason),
    /// The text pre-check found passwords or keys; the text is already dropped.
    Sensitive,
}

/// Classifies one file. `Err` = the file couldn't be read at all (skip it).
pub async fn analyze<C: Classifier>(
    id: u32,
    file: &ScannedFile,
    ctx: &AnalyzeCtx<C>,
    on_current: &(dyn Fn(CurrentFile) + Send + Sync),
) -> Result<AnalyzedFile, SkipReason> {
    let started = Instant::now();
    let skip_sensitive = ctx.privacy.mode == PrivacyMode::SkipSensitive;
    let flagged = sensitive::name_looks_sensitive(&file.name, file.ext.as_deref()) || {
        let (path, ext) = (file.path.clone(), file.ext.clone());
        tokio::task::spawn_blocking(move || sensitive::type_looks_sensitive(&path, ext.as_deref()))
            .await
            .unwrap_or(false)
    };
    if flagged && skip_sensitive {
        return Err(SkipReason::Sensitive);
    }
    let path = file.path.clone();
    let hash = tokio::task::spawn_blocking(move || scan::hash_file(&path))
        .await
        .map_err(|_| SkipReason::Permission)?
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                SkipReason::Permission
            } else {
                SkipReason::InUse
            }
        })?;

    let mut out = AnalyzedFile {
        id,
        path: file.path_text.clone(),
        rel_path: file.rel_path.clone(),
        name: file.name.clone(),
        ext: file.ext.clone(),
        kind: file.kind,
        size: file.size,
        hash,
        method: Method::Rule,
        ai_category: None,
        confidence: None,
        category: String::new(),
        review_reason: None,
        cached: false,
        likely_screenshot: false,
        elapsed_ms: 0,
    };

    if flagged {
        mark_sensitive(&mut out);
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }
    if !file.kind.uses_ai() {
        out.category = ctx.set.rule_category(file.kind).to_string();
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }
    let type_only = !ctx.use_ai
        || ctx.privacy.mode == PrivacyMode::MetadataOnly
        || ctx
            .privacy
            .never_read
            .iter()
            .any(|c| c == ctx.set.rule_category(file.kind));
    if type_only {
        if file.kind == FileKind::Image {
            let (path, name) = (file.path.clone(), file.name.clone());
            out.likely_screenshot =
                tokio::task::spawn_blocking(move || quick_screenshot_check(&path, &name))
                    .await
                    .unwrap_or(false);
        }
        out.category = ctx
            .set
            .type_category(file.kind, out.likely_screenshot)
            .to_string();
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }
    out.method = if file.kind == FileKind::Image {
        Method::Vision
    } else {
        Method::Text
    };

    let model_id = ctx.classifier.model_id().to_string();
    if let Some(hit) = ctx.cache.as_ref().and_then(|db| {
        db.cache_get(&out.hash, &model_id, &ctx.set_hash)
            .ok()
            .flatten()
    }) && ctx.set.ids().any(|i| i == hit.category)
    {
        out.cached = true;
        if hit.category == SENSITIVE {
            if skip_sensitive {
                return Err(SkipReason::Sensitive);
            }
            mark_sensitive(&mut out);
            out.elapsed_ms = started.elapsed().as_millis() as u64;
            return Ok(out);
        }
        apply_answer(&mut out, hit.category, hit.confidence, ctx.threshold);
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        return Ok(out);
    }

    let (path, name, ext, set) = (
        file.path.clone(),
        file.name.clone(),
        file.ext.clone().unwrap_or_default(),
        ctx.set.clone(),
    );
    let prepared = tokio::task::spawn_blocking(move || prepare(&path, &name, &ext, &set))
        .await
        .unwrap_or(Prepared::Review(ReviewReason::Failed, false));

    match prepared {
        Prepared::Sensitive => {
            // Remember the verdict (a category, not the text) so the file
            // isn't read again next time.
            if let Some(db) = &ctx.cache {
                let a = CachedAnswer {
                    category: SENSITIVE.into(),
                    confidence: 1.0,
                };
                if let Err(e) = db.cache_put(&out.hash, &model_id, &ctx.set_hash, &a) {
                    log::warn!("cache write failed: {e}");
                }
            }
            if skip_sensitive {
                return Err(SkipReason::Sensitive);
            }
            mark_sensitive(&mut out);
        }
        Prepared::ByType(reason) => {
            out.method = Method::Rule;
            out.category = ctx.set.type_category(file.kind, false).to_string();
            out.review_reason = Some(reason);
        }
        Prepared::Review(reason, likely) => {
            out.likely_screenshot = likely;
            out.category = NEEDS_REVIEW.into();
            out.review_reason = Some(reason);
        }
        Prepared::Ready {
            task,
            input,
            thumb,
            likely_screenshot,
        } => {
            out.likely_screenshot = likely_screenshot;
            on_current(CurrentFile {
                id,
                name: file.name.clone(),
                rel_path: file.rel_path.clone(),
                kind: file.kind,
                thumb,
            });
            match ctx.classifier.classify(task, input).await {
                Ok(c) => {
                    if let Some(db) = &ctx.cache {
                        let a = CachedAnswer {
                            category: c.category.clone(),
                            confidence: c.confidence,
                        };
                        if let Err(e) = db.cache_put(&out.hash, &model_id, &ctx.set_hash, &a) {
                            log::warn!("cache write failed: {e}");
                        }
                    }
                    apply_answer(&mut out, c.category, c.confidence, ctx.threshold);
                }
                Err(e) => {
                    // The error's kind only: its payload can echo the file's text.
                    log::warn!(
                        "classification failed for {}: {}",
                        crate::logging::path(&file.rel_path),
                        e.kind()
                    );
                    out.category = NEEDS_REVIEW.into();
                    out.review_reason = Some(ReviewReason::Failed);
                }
            }
        }
    }
    out.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(out)
}

fn mark_sensitive(out: &mut AnalyzedFile) {
    out.method = Method::Rule;
    out.category = SENSITIVE.into();
    out.review_reason = Some(ReviewReason::Sensitive);
}

fn apply_answer(out: &mut AnalyzedFile, category: String, confidence: f32, threshold: f32) {
    out.confidence = Some(confidence);
    if confidence < threshold {
        out.category = NEEDS_REVIEW.into();
        out.review_reason = Some(ReviewReason::LowConfidence);
    } else {
        out.category = category.clone();
    }
    out.ai_category = Some(category);
}

/// Screenshot heuristics without decoding the image (header-only size read),
/// for "sort by file type" mode.
fn quick_screenshot_check(path: &Path, name: &str) -> bool {
    screenshot::Signals {
        os_flag: screenshot::read_os_flag(path),
        name_match: screenshot::name_looks_like_screenshot(name),
        screen_size: image::image_dimensions(path)
            .is_ok_and(|(w, h)| screenshot::dims_look_like_screen(w, h)),
        camera: screenshot::read_camera(path),
    }
    .likely_screenshot()
}

/// Blocking: decode/extract and build the model input.
fn prepare(path: &Path, name: &str, ext: &str, set: &CategorySet) -> Prepared {
    if kind::kind_from_ext(Some(ext)) == FileKind::Image {
        let img = match load_image(path, ext) {
            Ok(img) => img,
            Err(e) => {
                log::info!("can't decode {}: {e}", crate::logging::path(name));
                return Prepared::Review(ReviewReason::Unreadable, false);
            }
        };
        let signals = screenshot::Signals {
            os_flag: screenshot::read_os_flag(path),
            name_match: screenshot::name_looks_like_screenshot(name),
            screen_size: screenshot::dims_look_like_screen(img.width(), img.height()),
            camera: screenshot::read_camera(path),
        };
        let prepared = inference::prepare_image(&img);
        drop(img); // free the full-size decode before inference
        let thumb = thumb_data_url(&prepared);
        Prepared::Ready {
            task: set.task(TaskKind::Image, signals.hints()),
            input: Input::Image(prepared),
            thumb,
            likely_screenshot: signals.likely_screenshot(),
        }
    } else {
        match extract::extract(path, ext) {
            // Checked here, before the text goes anywhere; dropped on a match.
            Extracted::Text(text) if sensitive::text_looks_sensitive(&text) => Prepared::Sensitive,
            Extracted::Text(text) => Prepared::Ready {
                task: set.task(TaskKind::Document, vec![]),
                input: Input::Text {
                    file_name: name.to_string(),
                    text,
                },
                thumb: None,
                likely_screenshot: false,
            },
            Extracted::NoText => Prepared::Review(ReviewReason::NoText, false),
            Extracted::Encrypted => Prepared::ByType(ReviewReason::Encrypted),
            Extracted::Unsupported => Prepared::Review(ReviewReason::Unsupported, false),
            Extracted::TooLarge => Prepared::Review(ReviewReason::TooLarge, false),
            Extracted::Failed(e) => {
                log::info!(
                    "can't extract text from {}: {e}",
                    crate::logging::path(name)
                );
                Prepared::Review(ReviewReason::Unreadable, false)
            }
        }
    }
}

/// Decodes any supported image, applying EXIF orientation.
pub fn load_image(path: &Path, ext: &str) -> Result<image::DynamicImage, String> {
    use image::ImageDecoder;
    if matches!(ext, "heic" | "heif" | "avif") {
        return load_with_os(path);
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// HEIC/AVIF: decoded by the OS (macOS ImageIO via the built-in `sips`).
/// Elsewhere unsupported for now; such files go to Needs Review.
#[cfg(target_os = "macos")]
fn load_with_os(path: &Path) -> Result<image::DynamicImage, String> {
    let tmp = std::env::temp_dir().join(format!(
        "bowerly-{}-{}.jpg",
        std::process::id(),
        blake3::hash(path.as_os_str().as_encoded_bytes()).to_hex()
    ));
    let status = std::process::Command::new("/usr/bin/sips")
        // Full size on purpose: `-Z` would also UPscale small images, and the
        // screenshot heuristics need the original dimensions.
        .args(["-s", "format", "jpeg"])
        .arg(path)
        .arg("--out")
        .arg(&tmp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let res = if status.success() {
        image::open(&tmp).map_err(|e| e.to_string())
    } else {
        Err(format!("sips exited with {status}"))
    };
    let _ = std::fs::remove_file(&tmp);
    res
}

#[cfg(not(target_os = "macos"))]
fn load_with_os(_path: &Path) -> Result<image::DynamicImage, String> {
    Err("HEIC/AVIF decoding is not available on this platform yet".into())
}

fn thumb_data_url(img: &image::RgbImage) -> Option<String> {
    use base64::Engine;
    let small = image::DynamicImage::ImageRgb8(img.clone())
        .thumbnail(120, 120)
        .to_rgb8();
    let mut buf = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 72)
        .encode_image(&small)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
    ))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers with a fixed category per task kind and records what it was asked.
    pub struct MockClassifier {
        pub image_answer: (String, f32),
        pub doc_answer: (String, f32),
        pub calls: Mutex<Vec<(TaskKind, Vec<String>)>>,
        /// Document text the model was given.
        pub texts: Mutex<Vec<String>>,
        pub fail: bool,
    }

    impl MockClassifier {
        pub fn new(img: &str, img_conf: f32, doc: &str, doc_conf: f32) -> Self {
            Self {
                image_answer: (img.into(), img_conf),
                doc_answer: (doc.into(), doc_conf),
                calls: Mutex::default(),
                texts: Mutex::default(),
                fail: false,
            }
        }
    }

    impl Classifier for MockClassifier {
        fn model_id(&self) -> &str {
            "mock"
        }
        fn classify(
            &self,
            task: Task,
            input: Input,
        ) -> impl Future<Output = Result<Classification, InferenceError>> + Send {
            let echoed = match &input {
                Input::Text { text, .. } => {
                    self.texts.lock().unwrap().push(text.clone());
                    text.clone()
                }
                _ => String::new(),
            };
            self.calls
                .lock()
                .unwrap()
                .push((task.kind, task.hints.clone()));
            let (category, confidence) = if task.kind == TaskKind::Image {
                self.image_answer.clone()
            } else {
                self.doc_answer.clone()
            };
            let fail = self.fail;
            async move {
                if fail {
                    // Like a real parse failure, the error echoes the model's output.
                    return Err(InferenceError::Parse(format!("boom: {echoed}")));
                }
                Ok(Classification {
                    category,
                    confidence,
                    token_prob: confidence,
                    self_reported: confidence,
                    elapsed_ms: 1,
                })
            }
        }
    }

    pub fn ctx(mock: MockClassifier, cache: Option<Arc<Db>>) -> AnalyzeCtx<MockClassifier> {
        let set = CategorySet::bundled_default();
        AnalyzeCtx {
            set_hash: set.ai_hash(),
            set: Arc::new(set),
            classifier: Arc::new(mock),
            cache,
            threshold: 0.55,
            use_ai: true,
            privacy: PrivacyOpts::default(),
        }
    }

    fn scanned(dir: &Path, name: &str) -> ScannedFile {
        let path = dir.join(name);
        let ext = kind::extension(name);
        ScannedFile {
            path_text: path.to_string_lossy().into(),
            rel_path: name.into(),
            name: name.into(),
            kind: kind::kind_from_ext(ext.as_deref()),
            ext,
            size: std::fs::metadata(&path).unwrap().len(),
            modified_ms: None,
            path,
        }
    }

    pub fn write_png(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 120, 40]))
            .save(path)
            .unwrap();
    }

    fn noop(_: CurrentFile) {}

    #[tokio::test]
    async fn routes_by_kind() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("Screenshot 2026-01-01.png"), 1179, 2556);
        std::fs::write(
            d.path().join("bill.txt"),
            "Invoice 42. Total due 120 USD by 1 January. Thank you.",
        )
        .unwrap();
        std::fs::write(d.path().join("clip.mp4"), "x").unwrap();
        let c = ctx(
            MockClassifier::new("screenshots_useful", 0.9, "invoices_receipts", 0.8),
            None,
        );

        let img = analyze(
            0,
            &scanned(d.path(), "Screenshot 2026-01-01.png"),
            &c,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(
            (img.method, img.category.as_str()),
            (Method::Vision, "screenshots_useful")
        );
        assert!(img.likely_screenshot);
        let doc = analyze(1, &scanned(d.path(), "bill.txt"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(
            (doc.method, doc.category.as_str()),
            (Method::Text, "invoices_receipts")
        );
        let vid = analyze(2, &scanned(d.path(), "clip.mp4"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(
            (vid.method, vid.category.as_str(), vid.confidence),
            (Method::Rule, "videos", None)
        );

        let calls = c.classifier.calls.lock().unwrap();
        assert_eq!(calls.len(), 2, "no AI for video");
        assert!(
            calls[0]
                .1
                .iter()
                .any(|h| h.contains("file name looks like a screenshot")),
            "{:?}",
            calls[0].1
        );
        assert!(
            calls[0]
                .1
                .iter()
                .any(|h| h.contains("phone or computer screen"))
        );
    }

    #[tokio::test]
    async fn low_confidence_and_unreadable_go_to_review() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("a.png"), 50, 50);
        std::fs::write(d.path().join("broken.jpg"), "not an image").unwrap();
        std::fs::write(d.path().join("empty.txt"), "  ").unwrap();
        std::fs::write(d.path().join("old.doc"), "x").unwrap();
        let c = ctx(MockClassifier::new("photos", 0.3, "study_work", 0.9), None);
        let a = analyze(0, &scanned(d.path(), "a.png"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(a.category, NEEDS_REVIEW);
        assert_eq!(a.ai_category.as_deref(), Some("photos"));
        assert_eq!(a.review_reason, Some(ReviewReason::LowConfidence));
        let r = |n: &'static str| {
            let c = &c;
            let f = scanned(d.path(), n);
            async move { analyze(0, &f, c, &noop).await.unwrap().review_reason }
        };
        assert_eq!(r("broken.jpg").await, Some(ReviewReason::Unreadable));
        assert_eq!(r("empty.txt").await, Some(ReviewReason::NoText));
        assert_eq!(r("old.doc").await, Some(ReviewReason::Unsupported));
    }

    #[tokio::test]
    async fn type_only_mode_never_calls_the_model() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("Screenshot 2026-01-01.png"), 1179, 2556);
        write_png(&d.path().join("holiday.png"), 300, 200);
        std::fs::write(d.path().join("bill.txt"), "Invoice 42. Total due 120 USD.").unwrap();
        let mut c = ctx(MockClassifier::new("photos", 0.9, "x", 0.9), None);
        c.use_ai = false;
        let cat = |n: &'static str| {
            let c = &c;
            let f = scanned(d.path(), n);
            async move { analyze(0, &f, c, &noop).await.unwrap() }
        };
        let shot = cat("Screenshot 2026-01-01.png").await;
        assert_eq!(
            (shot.category.as_str(), shot.method, shot.confidence),
            ("screenshots", Method::Rule, None)
        );
        assert_eq!(cat("holiday.png").await.category, "images");
        assert_eq!(cat("bill.txt").await.category, "documents");
        assert!(c.classifier.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn model_failure_goes_to_review() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("a.png"), 50, 50);
        let mut m = MockClassifier::new("photos", 0.9, "x", 0.9);
        m.fail = true;
        let a = analyze(0, &scanned(d.path(), "a.png"), &ctx(m, None), &noop)
            .await
            .unwrap();
        assert_eq!(
            (a.category.as_str(), a.review_reason),
            (NEEDS_REVIEW, Some(ReviewReason::Failed))
        );
    }

    #[tokio::test]
    async fn cache_skips_the_model_and_threshold_reapplies() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("a.png"), 64, 64);
        let db = Arc::new(Db::open_in_memory().unwrap());
        let c = ctx(
            MockClassifier::new("photos", 0.6, "x", 0.9),
            Some(db.clone()),
        );
        let first = analyze(0, &scanned(d.path(), "a.png"), &c, &noop)
            .await
            .unwrap();
        assert!(!first.cached && first.category == "photos");
        // Same content under another name: served from cache, model not called again.
        std::fs::copy(d.path().join("a.png"), d.path().join("copy.png")).unwrap();
        let mut c2 = ctx(MockClassifier::new("photos", 0.6, "x", 0.9), Some(db));
        c2.threshold = 0.7;
        let second = analyze(1, &scanned(d.path(), "copy.png"), &c2, &noop)
            .await
            .unwrap();
        assert!(second.cached);
        assert_eq!(second.hash, first.hash);
        assert_eq!(
            second.category, NEEDS_REVIEW,
            "stricter threshold applies to cached answers"
        );
        assert!(c2.classifier.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn reports_current_file_with_thumbnail() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("a.png"), 400, 300);
        let c = ctx(MockClassifier::new("photos", 0.9, "x", 0.9), None);
        let seen = Mutex::new(None);
        let cb = |cur: CurrentFile| *seen.lock().unwrap() = Some(cur);
        analyze(7, &scanned(d.path(), "a.png"), &c, &cb)
            .await
            .unwrap();
        let cur = seen.into_inner().unwrap().unwrap();
        assert_eq!(cur.id, 7);
        assert!(cur.thumb.unwrap().starts_with("data:image/jpeg;base64,"));
    }

    fn privacy_ctx(mode: PrivacyMode, never_read: &[&str]) -> AnalyzeCtx<MockClassifier> {
        let mut c = ctx(MockClassifier::new("photos", 0.9, "study_work", 0.9), None);
        c.privacy = PrivacyOpts {
            mode,
            never_read: never_read.iter().map(|s| s.to_string()).collect(),
        };
        c
    }

    fn sensitive_files(dir: &Path) {
        std::fs::write(
            dir.join("my passwords.txt"),
            "Shopping list: apples, bread and milk.",
        )
        .unwrap();
        std::fs::write(dir.join("server.pem"), "-----BEGIN PRIVATE KEY-----\nabc\n").unwrap();
        std::fs::write(
            dir.join("accounts.csv"),
            "Site,Username,Password\nmail,me,hunter2-very-secret\nbank,me,another-secret\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("notes.txt"),
            "Meeting notes about the quarterly garden project.",
        )
        .unwrap();
    }

    #[tokio::test]
    async fn sensitive_files_never_reach_the_model() {
        let d = tempfile::tempdir().unwrap();
        sensitive_files(d.path());
        let c = privacy_ctx(PrivacyMode::Content, &[]);
        for name in ["my passwords.txt", "server.pem", "accounts.csv"] {
            let a = analyze(0, &scanned(d.path(), name), &c, &noop)
                .await
                .unwrap();
            assert_eq!(
                (a.category.as_str(), a.method, a.review_reason),
                (SENSITIVE, Method::Rule, Some(ReviewReason::Sensitive)),
                "{name}"
            );
        }
        let notes = analyze(0, &scanned(d.path(), "notes.txt"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(notes.category, "study_work");
        let texts = c.classifier.texts.lock().unwrap();
        assert_eq!(texts.len(), 1, "only notes.txt went to the model");
        assert!(texts.iter().all(|t| !t.contains("hunter2")));
    }

    #[tokio::test]
    async fn skip_mode_leaves_sensitive_files_out() {
        let d = tempfile::tempdir().unwrap();
        sensitive_files(d.path());
        let db = Arc::new(Db::open_in_memory().unwrap());
        let mut c = privacy_ctx(PrivacyMode::SkipSensitive, &[]);
        c.cache = Some(db.clone());
        for name in ["my passwords.txt", "server.pem", "accounts.csv"] {
            let r = analyze(0, &scanned(d.path(), name), &c, &noop).await;
            assert_eq!(r.err(), Some(SkipReason::Sensitive), "{name}");
        }
        // The content verdict is remembered (as a category, not text) and still skips.
        let again = analyze(0, &scanned(d.path(), "accounts.csv"), &c, &noop).await;
        assert_eq!(again.err(), Some(SkipReason::Sensitive));
        assert!(c.classifier.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn metadata_only_and_never_read_categories_skip_contents() {
        let d = tempfile::tempdir().unwrap();
        sensitive_files(d.path());
        write_png(&d.path().join("holiday.png"), 300, 200);
        let c = privacy_ctx(PrivacyMode::MetadataOnly, &[]);
        let notes = analyze(0, &scanned(d.path(), "notes.txt"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(
            (notes.category.as_str(), notes.method),
            ("documents", Method::Rule)
        );
        // Names still count; contents are never opened, so the CSV isn't recognised.
        let pw = analyze(0, &scanned(d.path(), "my passwords.txt"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(pw.category, SENSITIVE);
        let csv = analyze(0, &scanned(d.path(), "accounts.csv"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(csv.category, "spreadsheets");
        assert!(c.classifier.calls.lock().unwrap().is_empty());

        let c = privacy_ctx(PrivacyMode::Content, &["images"]);
        let img = analyze(0, &scanned(d.path(), "holiday.png"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(img.category, "images");
        let notes = analyze(0, &scanned(d.path(), "notes.txt"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(notes.category, "study_work", "other types are still read");
        assert_eq!(c.classifier.calls.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn password_protected_files_are_sorted_by_type() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("statement.pdf"),
            "%PDF-1.7\ntrailer\n<< /Root 1 0 R /Encrypt 5 0 R >>\n%%EOF",
        )
        .unwrap();
        let c = privacy_ctx(PrivacyMode::Content, &[]);
        let a = analyze(0, &scanned(d.path(), "statement.pdf"), &c, &noop)
            .await
            .unwrap();
        assert_eq!(
            (a.category.as_str(), a.method, a.review_reason),
            ("pdfs", Method::Rule, Some(ReviewReason::Encrypted))
        );
        assert!(c.classifier.calls.lock().unwrap().is_empty());
    }

    /// Captures every log record in this test binary.
    struct Capture(Mutex<Vec<String>>);
    impl log::Log for Capture {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, r: &log::Record) {
            self.0
                .lock()
                .unwrap()
                .push(format!("{} {}", r.target(), r.args()));
        }
        fn flush(&self) {}
    }
    static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));

    fn db_text(db: &Db) -> String {
        let conn = db.conn();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut out = String::new();
        for t in tables {
            let mut stmt = conn.prepare(&format!("SELECT * FROM \"{t}\"")).unwrap();
            let n = stmt.column_count();
            let mut rows = stmt.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                for i in 0..n {
                    use rusqlite::types::ValueRef;
                    match row.get_ref(i).unwrap() {
                        ValueRef::Text(b) | ValueRef::Blob(b) => {
                            out.push_str(&String::from_utf8_lossy(b));
                            out.push('\n');
                        }
                        _ => {}
                    }
                }
            }
        }
        out
    }

    #[tokio::test]
    async fn extracted_text_never_reaches_logs_db_or_disk() {
        const MARKER: &str = "zqxmarker4471";
        if log::set_logger(&CAPTURE).is_ok() {
            log::set_max_level(log::LevelFilter::Trace);
        }
        crate::logging::set_log_paths(false);
        let d = tempfile::tempdir().unwrap();
        let body = format!("Quarterly garden project report. The code word is {MARKER}. Thanks.");
        std::fs::write(d.path().join("report.txt"), &body).unwrap();
        std::fs::write(d.path().join("broken.txt"), format!("{body} (second copy)")).unwrap();
        let before: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        let db = Arc::new(Db::open_in_memory().unwrap());

        // A normal run: the text reaches the model (in memory) and nowhere else.
        let ok = ctx(
            MockClassifier::new("photos", 0.9, "study_work", 0.9),
            Some(db.clone()),
        );
        let a = analyze(0, &scanned(d.path(), "report.txt"), &ok, &noop)
            .await
            .unwrap();
        assert_eq!(a.category, "study_work");
        assert!(
            ok.classifier.texts.lock().unwrap()[0].contains(MARKER),
            "the text was read"
        );

        // A failing run whose error echoes the text, as a model parse error can.
        let mut m = MockClassifier::new("photos", 0.9, "study_work", 0.9);
        m.fail = true;
        let bad = ctx(m, Some(db.clone()));
        let b = analyze(1, &scanned(d.path(), "broken.txt"), &bad, &noop)
            .await
            .unwrap();
        assert_eq!(b.review_reason, Some(ReviewReason::Failed));

        let logs = CAPTURE.0.lock().unwrap().join("\n");
        assert!(
            logs.contains("classification failed"),
            "the failure was logged: {logs}"
        );
        assert!(!logs.contains(MARKER), "extracted text in the logs");
        assert!(
            !logs.contains("broken.txt"),
            "file name logged without opt-in"
        );
        let stored = db_text(&db);
        assert!(stored.contains(&a.hash), "the cache holds the hash");
        assert!(
            !stored.contains(MARKER),
            "extracted text in the database/cache"
        );
        let after: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(before, after, "nothing written next to the files");
        let tmp_hit = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with("bowerly-"))
            .filter_map(|e| std::fs::read(e.path()).ok())
            .any(|bytes| String::from_utf8_lossy(&bytes).contains(MARKER));
        assert!(!tmp_hit, "extracted text in a temp file");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decodes_heic_via_os() {
        let d = tempfile::tempdir().unwrap();
        let png = d.path().join("a.png");
        write_png(&png, 300, 200);
        let heic = d.path().join("a.heic");
        let ok = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&png)
            .arg("--out")
            .arg(&heic)
            .output()
            .unwrap()
            .status
            .success();
        if !ok {
            return; // older macOS without HEIC encode
        }
        let img = load_image(&heic, "heic").unwrap();
        assert_eq!((img.width(), img.height()), (300, 200));
    }
}
