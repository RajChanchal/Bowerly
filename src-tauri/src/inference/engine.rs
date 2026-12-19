//! llama.cpp engine running on its own OS thread.
//!
//! `LlamaContext` borrows the model and is not `Send`, so the model, the
//! vision (mtmd) context and the llama context all live on one dedicated
//! thread. Requests arrive over a channel; each gets a one-shot reply. This
//! also serialises inference (llama contexts are not re-entrant); the M4
//! queue's concurrency setting controls I/O and extraction around it.

use super::prompt::{self, MAX_OUTPUT_TOKENS};
use super::{Classification, InferenceError, Input, Task, TaskKind, blend_confidence};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaChatTemplate, LlamaModel};
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker,
};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use serde::Serialize;
use std::ffi::CString;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Instant;

const N_CTX: u32 = 4096;
const N_BATCH: u32 = 2048;
const N_UBATCH: u32 = 512;

static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();

fn backend() -> Result<&'static LlamaBackend, InferenceError> {
    BACKEND
        .get_or_init(|| {
            // Route llama.cpp's very chatty stderr logging into `log` at debug level only.
            llama_cpp_2::send_logs_to_tracing(
                llama_cpp_2::LogOptions::default().with_logs_enabled(false),
            );
            LlamaBackend::init().map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| InferenceError::Load(e.clone()))
}

#[derive(Debug, Clone)]
pub struct EngineOptions {
    pub model_path: PathBuf,
    pub mmproj_path: PathBuf,
    /// Try the GPU first (Metal/Vulkan); falls back to CPU automatically.
    pub prefer_gpu: bool,
    pub n_threads: i32,
}

impl EngineOptions {
    pub fn new(model_path: PathBuf, mmproj_path: PathBuf) -> Self {
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        // Leave headroom for the UI and file I/O.
        let n_threads = (n.saturating_sub(2)).clamp(1, 8) as i32;
        Self {
            model_path,
            mmproj_path,
            prefer_gpu: true,
            n_threads,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadInfo {
    pub gpu: bool,
    pub vision: bool,
    pub load_ms: u64,
}

struct Request {
    task: Task,
    input: Input,
    reply: tokio::sync::oneshot::Sender<Result<Classification, InferenceError>>,
}

/// Cheap to share (`Arc`). Dropping the last handle stops the thread and
/// **waits** until the model is freed: GPU (Metal) buffers must be released
/// before process exit, or ggml's global destructors abort.
pub struct EngineHandle {
    tx: Option<mpsc::Sender<Request>>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub info: LoadInfo,
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        drop(self.tx.take()); // closes the channel → the engine loop ends
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl EngineHandle {
    /// Loads the model on a new thread; blocks until loaded (or failed).
    pub fn spawn(opts: EngineOptions) -> Result<Self, InferenceError> {
        let (tx, rx) = mpsc::channel::<Request>();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("bowerly-inference".into())
            .spawn(move || run(opts, ready_tx, rx))
            .map_err(|e| InferenceError::Load(e.to_string()))?;
        let info = match ready_rx.recv() {
            Ok(Ok(info)) => info,
            Ok(Err(e)) => {
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => return Err(InferenceError::Stopped),
        };
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
            info,
        })
    }

    fn send(
        &self,
        task: Task,
        input: Input,
    ) -> Result<
        tokio::sync::oneshot::Receiver<Result<Classification, InferenceError>>,
        InferenceError,
    > {
        let (reply, rx) = tokio::sync::oneshot::channel();
        let tx = self.tx.as_ref().ok_or(InferenceError::Stopped)?;
        tx.send(Request { task, input, reply })
            .map_err(|_| InferenceError::Stopped)?;
        Ok(rx)
    }

    pub async fn classify(
        &self,
        task: Task,
        input: Input,
    ) -> Result<Classification, InferenceError> {
        self.send(task, input)?
            .await
            .map_err(|_| InferenceError::Stopped)?
    }

    pub fn classify_blocking(
        &self,
        task: Task,
        input: Input,
    ) -> Result<Classification, InferenceError> {
        self.send(task, input)?
            .blocking_recv()
            .map_err(|_| InferenceError::Stopped)?
    }
}

fn load_model(
    backend: &LlamaBackend,
    opts: &EngineOptions,
) -> Result<(LlamaModel, bool), InferenceError> {
    let attempt = |gpu: bool| {
        let params = LlamaModelParams::default().with_n_gpu_layers(if gpu { 999 } else { 0 });
        LlamaModel::load_from_file(backend, &opts.model_path, &params)
    };
    if opts.prefer_gpu && cfg!(any(target_os = "macos", windows)) {
        match attempt(true) {
            Ok(m) => return Ok((m, true)),
            Err(e) => log::warn!("GPU model load failed ({e}); falling back to CPU"),
        }
    }
    attempt(false)
        .map(|m| (m, false))
        .map_err(|e| InferenceError::Load(e.to_string()))
}

fn run(
    opts: EngineOptions,
    ready: mpsc::SyncSender<Result<LoadInfo, InferenceError>>,
    rx: mpsc::Receiver<Request>,
) {
    let started = Instant::now();
    let setup = (|| {
        let backend = backend()?;
        let (model, gpu) = load_model(backend, &opts)?;
        let mmproj = opts
            .mmproj_path
            .to_str()
            .ok_or_else(|| InferenceError::Load("non-UTF-8 path".into()))?;
        let mparams = MtmdContextParams {
            use_gpu: gpu,
            print_timings: false,
            n_threads: opts.n_threads,
            media_marker: CString::new(mtmd_default_marker()).expect("marker has no NUL"),
            image_min_tokens: -1,
            image_max_tokens: -1,
        };
        let mtmd = MtmdContext::init_from_file(mmproj, &model, &mparams)
            .map_err(|e| InferenceError::Load(format!("vision projector: {e}")))?;
        Ok::<_, InferenceError>((backend, model, mtmd, gpu))
    })();
    let (backend, model, mut mtmd, gpu) = match setup {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let cparams = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(N_CTX))
        .with_n_batch(N_BATCH)
        .with_n_ubatch(N_UBATCH)
        .with_n_threads(opts.n_threads)
        .with_n_threads_batch(opts.n_threads);
    let mut ctx = match model.new_context(backend, cparams) {
        Ok(c) => c,
        Err(e) => {
            let _ = ready.send(Err(InferenceError::Load(format!("context: {e}"))));
            return;
        }
    };
    let template = model.chat_template(None).ok();
    if template.is_none() {
        log::warn!("model has no chat template; using ChatML");
    }
    let info = LoadInfo {
        gpu,
        vision: mtmd.support_vision(),
        load_ms: started.elapsed().as_millis() as u64,
    };
    log::info!("inference engine ready: {info:?}");
    if ready.send(Ok(info)).is_err() {
        return;
    }

    for req in rx {
        let started = Instant::now();
        let result = classify(
            &model,
            &mut ctx,
            &mut mtmd,
            template.as_ref(),
            &req.task,
            &req.input,
        )
        .map(|mut c| {
            c.elapsed_ms = started.elapsed().as_millis() as u64;
            c
        });
        let _ = req.reply.send(result);
    }
    log::info!("inference engine stopped");
}

fn run_err(e: impl std::fmt::Display) -> InferenceError {
    InferenceError::Run(e.to_string())
}

fn classify(
    model: &LlamaModel,
    ctx: &mut LlamaContext<'_>,
    mtmd: &mut MtmdContext,
    template: Option<&LlamaChatTemplate>,
    task: &Task,
    input: &Input,
) -> Result<Classification, InferenceError> {
    prompt::validate(task)?;
    let marker = mtmd_default_marker();
    let (user, bitmaps) = match (task.kind, input) {
        (TaskKind::Image, Input::Image(img)) => {
            if !mtmd.support_vision() {
                return Err(InferenceError::InvalidTask(
                    "model has no vision support".into(),
                ));
            }
            let bmp = MtmdBitmap::from_image_data(img.width(), img.height(), img.as_raw())
                .map_err(run_err)?;
            (prompt::user_prompt(task, None, marker), vec![bmp])
        }
        (TaskKind::Document, Input::Text { file_name, text }) => (
            prompt::user_prompt(task, Some((file_name, text)), marker),
            vec![],
        ),
        _ => {
            return Err(InferenceError::InvalidTask(
                "task kind does not match input".into(),
            ));
        }
    };

    let formatted = match template {
        Some(t) => {
            let msg = LlamaChatMessage::new("user".into(), user).map_err(run_err)?;
            model
                .apply_chat_template(t, &[msg], true)
                .map_err(run_err)?
        }
        None => format!("<|im_start|>user\n{user}<|im_end|>\n<|im_start|>assistant\n"),
    };

    ctx.clear_kv_cache();
    let refs: Vec<&MtmdBitmap> = bitmaps.iter().collect();
    let chunks = mtmd
        .tokenize(
            MtmdInputText {
                text: formatted,
                add_special: true,
                parse_special: true,
            },
            &refs,
        )
        .map_err(run_err)?;
    if chunks.total_tokens() as u32 + MAX_OUTPUT_TOKENS as u32 >= N_CTX {
        return Err(InferenceError::InvalidTask(
            "input too long for context".into(),
        ));
    }
    let prompt_end = chunks
        .eval_chunks(mtmd, ctx, 0, 0, N_BATCH as i32, true)
        .map_err(run_err)?;

    let grammar = prompt::grammar(&task.categories);
    let mut sampler = LlamaSampler::grammar(model, &grammar, "root").map_err(run_err)?;
    let vocab = model.vocab();
    let mut batch = LlamaBatch::new(1, 1);
    let mut bytes: Vec<u8> = Vec::new();
    // (byte offset where the token's text starts, probability of the token)
    let mut token_spans: Vec<(usize, f32)> = Vec::new();

    for n_past in (prompt_end..).take(MAX_OUTPUT_TOKENS) {
        let mut candidates = ctx.token_data_array_ith(-1);
        candidates.apply_sampler(&mut sampler);
        let (token, p) =
            greedy_with_prob(&candidates.data).ok_or_else(|| run_err("no valid token"))?;
        if vocab.is_eog(token) {
            break;
        }
        sampler.accept(token);
        token_spans.push((bytes.len(), p));
        bytes.extend(vocab.token_to_piece(token, false, None));
        batch.clear();
        batch.add(token, n_past, &[0], true).map_err(run_err)?;
        ctx.decode(&mut batch).map_err(run_err)?;
    }

    let text = String::from_utf8_lossy(&bytes).into_owned();
    let parsed = prompt::parse(&text, &task.categories)?;
    let token_prob = category_probability(&text, &parsed.category, &token_spans);
    Ok(Classification {
        confidence: blend_confidence(token_prob, parsed.confidence),
        category: parsed.category,
        token_prob,
        self_reported: parsed.confidence,
        elapsed_ms: 0,
    })
}

/// Greedy pick + its probability after softmax over grammar-valid tokens
/// (the grammar sampler sets invalid logits to -inf).
fn greedy_with_prob(
    data: &[llama_cpp_2::token::data::LlamaTokenData],
) -> Option<(LlamaToken, f32)> {
    let max = data
        .iter()
        .map(|d| d.logit())
        .filter(|l| l.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return None;
    }
    let mut sum = 0f64;
    let mut best = None;
    for d in data {
        let l = d.logit();
        if !l.is_finite() {
            continue;
        }
        sum += f64::from((l - max).exp());
        if l == max && best.is_none() {
            best = Some(d.id());
        }
    }
    best.map(|t| (t, (1.0 / sum) as f32))
}

/// Product of the probabilities of the tokens that produced the category id.
/// The grammar forces the shape `{"category": "<id>"`, so the id's span is known.
fn category_probability(text: &str, category: &str, spans: &[(usize, f32)]) -> f32 {
    let Some(key) = text.find("\"category\"") else {
        return 0.0;
    };
    let Some(open) = text[key + 10..].find('"').map(|i| key + 10 + i + 1) else {
        return 0.0;
    };
    let (start, end) = (open, open + category.len());
    let mut prob = 1f32;
    let mut any = false;
    for (i, &(offset, p)) in spans.iter().enumerate() {
        let next = spans.get(i + 1).map(|s| s.0).unwrap_or(text.len());
        if offset < end && next > start {
            prob *= p;
            any = true;
        }
    }
    if any { prob } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_probability_multiplies_overlapping_tokens() {
        let text = r#"{"category": "screenshot_useful", "confidence": 0.9}"#;
        let cat_start = text.find("screenshot").unwrap();
        // Tokens: prefix | "screenshot" | "_useful" | rest
        let spans = vec![
            (0, 1.0),
            (cat_start, 0.8),
            (cat_start + 10, 0.5),
            (cat_start + 17, 1.0),
        ];
        let p = category_probability(text, "screenshot_useful", &spans);
        assert!((p - 0.4).abs() < 1e-6, "{p}");
    }

    #[test]
    fn greedy_prob_ignores_masked_tokens() {
        use llama_cpp_2::token::data::LlamaTokenData;
        let data = vec![
            LlamaTokenData::new(LlamaToken::new(0), f32::NEG_INFINITY, 0.0),
            LlamaTokenData::new(LlamaToken::new(1), 2.0, 0.0),
            LlamaTokenData::new(LlamaToken::new(2), 2.0f32 - 2f32.ln(), 0.0), // half as likely
        ];
        let (t, p) = greedy_with_prob(&data).unwrap();
        assert_eq!(t, LlamaToken::new(1));
        assert!((p - 2.0 / 3.0).abs() < 1e-5, "{p}");
    }
}
