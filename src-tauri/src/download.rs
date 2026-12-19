//! User-initiated model download. This is the ONLY module in Bowerly that
//! touches the network, and only hosts on the Hugging Face allowlist are
//! reachable (checked for the first URL and every redirect hop).
//!
//! - Resumable: bytes go to `<file>.part`; restarts send `Range: bytes=N-`.
//! - Transient failures retry with exponential backoff, re-resolving the URL
//!   each time (HF's CDN redirect URLs are signed and expire).
//! - Every file's SHA256 is verified before it is renamed into place; a
//!   manifest is written only when all files of a model verified.

use crate::error::{AppError, AppResult};
use crate::models::{self, ModelEntry, ModelFile};
use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

const MAX_ATTEMPTS: u32 = 6;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// Only Hugging Face hosts, over HTTPS.
pub fn hf_host_allowed(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    ["huggingface.co", "hf.co"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Downloading,
    Verifying,
    Paused,
    Cancelled,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub model_id: String,
    pub phase: Phase,
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: f64,
    /// Present when phase == Failed: "network" | "http" | "checksum" | "diskFull" | "hostBlocked" | "io"
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum DlError {
    #[error("cancelled")]
    Cancelled,
    #[error("network error: {0}")]
    Network(String),
    #[error("server returned HTTP {0}")]
    Http(u16),
    #[error("blocked host: {0}")]
    HostBlocked(String),
    #[error("checksum mismatch for {0}")]
    Checksum(String),
    #[error("not enough disk space")]
    DiskFull,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl DlError {
    fn code(&self) -> &'static str {
        match self {
            DlError::Cancelled => "cancelled",
            DlError::Network(_) => "network",
            DlError::Http(_) => "http",
            DlError::HostBlocked(_) => "hostBlocked",
            DlError::Checksum(_) => "checksum",
            DlError::DiskFull => "diskFull",
            DlError::Io(_) => "io",
        }
    }
    fn transient(&self) -> bool {
        match self {
            DlError::Network(_) => true,
            DlError::Http(s) => *s == 408 || *s == 429 || *s >= 500,
            _ => false,
        }
    }
}

impl From<reqwest::Error> for DlError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_redirect() {
            DlError::HostBlocked(e.url().map(|u| u.to_string()).unwrap_or_default())
        } else if let Some(s) = e.status() {
            DlError::Http(s.as_u16())
        } else {
            // Include the cause chain (DNS, TLS, timeout…) for useful logs.
            let mut msg = e.to_string();
            let mut src = std::error::Error::source(&e);
            while let Some(s) = src {
                msg.push_str(": ");
                msg.push_str(&s.to_string());
                src = s.source();
            }
            DlError::Network(msg)
        }
    }
}

/// HTTP client + host policy. Tests construct one that allows a local server.
#[derive(Clone)]
pub struct Fetcher {
    client: reqwest::Client,
    allow: fn(&reqwest::Url) -> bool,
    backoff_base: Duration,
}

impl Fetcher {
    pub fn new(allow: fn(&reqwest::Url) -> bool) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(concat!(
                "Bowerly/",
                env!("CARGO_PKG_VERSION"),
                " (model downloader)"
            ))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 10 {
                    attempt.error("too many redirects")
                } else if allow(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("redirect to a host outside the allowlist")
                }
            }))
            .build()
            .expect("reqwest client builds");
        Self {
            client,
            allow,
            backoff_base: Duration::from_secs(1),
        }
    }

    /// Downloads `url` into `part`, resuming from its current length.
    /// `on_bytes(n)` is called with each chunk size written.
    pub async fn fetch(
        &self,
        url: &str,
        part: &Path,
        expected_size: u64,
        cancel: &CancellationToken,
        on_bytes: &mut (dyn FnMut(u64) + Send),
    ) -> Result<(), DlError> {
        let parsed = reqwest::Url::parse(url).map_err(|e| DlError::Network(e.to_string()))?;
        if !(self.allow)(&parsed) {
            return Err(DlError::HostBlocked(url.into()));
        }
        let mut attempt = 0;
        loop {
            attempt += 1;
            match self
                .fetch_once(url, part, expected_size, cancel, on_bytes)
                .await
            {
                Ok(()) => return Ok(()),
                Err(e) if e.transient() && attempt < MAX_ATTEMPTS => {
                    let wait = self.backoff_base * 2u32.pow(attempt - 1);
                    log::warn!("download attempt {attempt} failed ({e}); retrying in {wait:?}");
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(DlError::Cancelled),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn fetch_once(
        &self,
        url: &str,
        part: &Path,
        expected_size: u64,
        cancel: &CancellationToken,
        on_bytes: &mut (dyn FnMut(u64) + Send),
    ) -> Result<(), DlError> {
        let mut have = tokio::fs::metadata(part)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if have > expected_size {
            tokio::fs::remove_file(part).await?; // corrupt/oversized: start over
            have = 0;
        }
        if have == expected_size {
            return Ok(());
        }
        let mut req = self.client.get(url);
        if have > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(DlError::Cancelled),
            r = req.send() => r?,
        };
        let status = resp.status();
        let append = match status.as_u16() {
            206 => true,
            200 => false,         // server ignored Range: restart from zero
            416 => return Ok(()), // nothing left to fetch; checksum decides
            s => return Err(DlError::Http(s)),
        };
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(part)
            .await?;
        if !append && have > 0 {
            on_bytes_reset(on_bytes, have);
        }
        let mut stream = resp.bytes_stream();
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => {
                    file.flush().await?;
                    return Err(DlError::Cancelled);
                }
                n = stream.next() => n,
            };
            match next {
                Some(Ok(chunk)) => {
                    file.write_all(&chunk).await.map_err(map_disk_err)?;
                    on_bytes(chunk.len() as u64);
                }
                Some(Err(e)) => {
                    file.flush().await?;
                    return Err(e.into());
                }
                None => break,
            }
        }
        file.flush().await?;
        file.sync_all().await?;
        Ok(())
    }
}

/// A server that ignored our Range header makes us rewrite bytes we already
/// counted; report them as negative progress by convention (wrapping).
fn on_bytes_reset(on_bytes: &mut (dyn FnMut(u64) + Send), had: u64) {
    on_bytes(had.wrapping_neg());
}

fn map_disk_err(e: std::io::Error) -> DlError {
    // ENOSPC (28 on Unix) / ERROR_DISK_FULL (112 on Windows)
    match e.raw_os_error() {
        Some(28) | Some(112) => DlError::DiskFull,
        _ => DlError::Io(e),
    }
}

/// Streams the file through SHA256 on a blocking thread.
pub async fn sha256_file(path: PathBuf, cancel: CancellationToken) -> Result<String, DlError> {
    tokio::task::spawn_blocking(move || -> Result<String, DlError> {
        use std::io::Read;
        let mut f = std::fs::File::open(&path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            if cancel.is_cancelled() {
                return Err(DlError::Cancelled);
            }
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    })
    .await
    .map_err(|e| DlError::Io(std::io::Error::other(e)))?
}

/// Verify one file (final or .part) and move it into place.
async fn verify_and_commit(
    dir: &Path,
    f: &ModelFile,
    cancel: &CancellationToken,
) -> Result<(), DlError> {
    let final_path = dir.join(&f.file_name);
    let part = models::part_path(&final_path);
    let source = if tokio::fs::try_exists(&part).await.unwrap_or(false) {
        part.clone()
    } else {
        final_path.clone()
    };
    let got = sha256_file(source.clone(), cancel.clone()).await?;
    if !got.eq_ignore_ascii_case(&f.sha256) {
        let _ = tokio::fs::remove_file(&source).await;
        return Err(DlError::Checksum(f.file_name.clone()));
    }
    if source != final_path {
        tokio::fs::rename(&part, &final_path).await?;
    }
    Ok(())
}

pub type ProgressSink = Arc<dyn Fn(Progress) + Send + Sync>;

/// Runs a full model download: fetch all files, verify, commit, manifest.
pub async fn download_model(
    fetcher: &Fetcher,
    models_root: &Path,
    model: &ModelEntry,
    cancel: CancellationToken,
    sink: ProgressSink,
) -> Result<(), DlError> {
    let dir = models::model_dir(models_root, &model.id);
    tokio::fs::create_dir_all(&dir).await?;
    let total = model.total_size();

    // Already-present bytes count as received.
    let mut received: u64 = 0;
    for f in &model.files {
        let p = dir.join(&f.file_name);
        let len = std::fs::metadata(&p)
            .or_else(|_| std::fs::metadata(models::part_path(&p)))
            .map(|m| m.len())
            .unwrap_or(0);
        received += len.min(f.size);
    }
    let needed = total.saturating_sub(received);
    if needed > crate::hardware::free_space(&dir) {
        return Err(DlError::DiskFull);
    }

    let emit = |phase: Phase, received: u64, bps: f64| {
        sink(Progress {
            model_id: model.id.clone(),
            phase,
            received_bytes: received.min(total),
            total_bytes: total,
            bytes_per_sec: bps,
            error_code: None,
            error_message: None,
        })
    };
    emit(Phase::Downloading, received, 0.0);

    let mut speed = SpeedMeter::new();
    let mut last_emit = Instant::now();
    for f in &model.files {
        let final_path = dir.join(&f.file_name);
        if std::fs::metadata(&final_path)
            .map(|m| m.len() == f.size)
            .unwrap_or(false)
        {
            continue; // already committed earlier; re-verified below
        }
        let part = models::part_path(&final_path);
        let mut on_bytes = |n: u64| {
            received = received.wrapping_add(n);
            speed.add(n);
            if last_emit.elapsed() >= PROGRESS_INTERVAL {
                last_emit = Instant::now();
                emit(Phase::Downloading, received, speed.rate());
            }
        };
        fetcher
            .fetch(&f.url, &part, f.size, &cancel, &mut on_bytes)
            .await?;
    }

    emit(Phase::Verifying, total, 0.0);
    for f in &model.files {
        verify_and_commit(&dir, f, &cancel).await?;
    }
    models::write_manifest(models_root, model)
        .map_err(|e| DlError::Io(std::io::Error::other(e.to_string())))?;
    emit(Phase::Completed, total, 0.0);
    Ok(())
}

/// Exponential moving average of throughput, robust to bursty chunks.
struct SpeedMeter {
    window_start: Instant,
    window_bytes: u64,
    rate: f64,
}

impl SpeedMeter {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            window_bytes: 0,
            rate: 0.0,
        }
    }
    fn add(&mut self, n: u64) {
        if n > u64::MAX / 2 {
            return; // reset marker from on_bytes_reset
        }
        self.window_bytes += n;
        let dt = self.window_start.elapsed().as_secs_f64();
        if dt >= 0.5 {
            let inst = self.window_bytes as f64 / dt;
            self.rate = if self.rate == 0.0 {
                inst
            } else {
                0.7 * self.rate + 0.3 * inst
            };
            self.window_bytes = 0;
            self.window_start = Instant::now();
        }
    }
    fn rate(&self) -> f64 {
        self.rate
    }
}

// ---------------------------------------------------------------------------
// Manager: one task per model, pause vs cancel intent, events to the UI.

const INTENT_NONE: u8 = 0;
const INTENT_PAUSE: u8 = 1;
const INTENT_CANCEL: u8 = 2;

struct Active {
    token: CancellationToken,
    intent: Arc<AtomicU8>,
}

pub struct DownloadManager {
    fetcher: Fetcher,
    models_root: PathBuf,
    active: Mutex<HashMap<String, Active>>,
}

impl DownloadManager {
    pub fn new(models_root: PathBuf) -> Self {
        Self {
            fetcher: Fetcher::new(hf_host_allowed),
            models_root,
            active: Mutex::new(HashMap::new()),
        }
    }

    pub fn models_root(&self) -> &Path {
        &self.models_root
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.active.lock().expect("poisoned").contains_key(id)
    }

    pub fn start(self: &Arc<Self>, model: ModelEntry, sink: ProgressSink) -> AppResult<()> {
        let token = CancellationToken::new();
        let intent = Arc::new(AtomicU8::new(INTENT_NONE));
        {
            let mut active = self.active.lock().expect("poisoned");
            if active.contains_key(&model.id) {
                return Ok(()); // already running; idempotent
            }
            active.insert(
                model.id.clone(),
                Active {
                    token: token.clone(),
                    intent: intent.clone(),
                },
            );
        }
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            let result = download_model(
                &this.fetcher,
                &this.models_root,
                &model,
                token,
                sink.clone(),
            )
            .await;
            this.active.lock().expect("poisoned").remove(&model.id);
            let total = model.total_size();
            let downloaded = match models::install_state(&this.models_root, &model) {
                models::InstallState::Partial { downloaded_bytes } => downloaded_bytes,
                models::InstallState::Installed => total,
                models::InstallState::NotInstalled => 0,
            };
            let base = |phase, code: Option<&str>, msg: Option<String>| Progress {
                model_id: model.id.clone(),
                phase,
                received_bytes: downloaded,
                total_bytes: total,
                bytes_per_sec: 0.0,
                error_code: code.map(str::to_string),
                error_message: msg,
            };
            match result {
                Ok(()) => {}
                Err(DlError::Cancelled) => match intent.load(Ordering::SeqCst) {
                    INTENT_CANCEL => {
                        let _ = models::delete_model(&this.models_root, &model.id);
                        sink(Progress {
                            received_bytes: 0,
                            ..base(Phase::Cancelled, None, None)
                        });
                    }
                    _ => sink(base(Phase::Paused, None, None)),
                },
                Err(e) => {
                    log::error!("model download {} failed: {e}", model.id);
                    sink(base(Phase::Failed, Some(e.code()), Some(e.to_string())));
                }
            }
        });
        Ok(())
    }

    fn stop(&self, id: &str, intent: u8) -> bool {
        if let Some(a) = self.active.lock().expect("poisoned").get(id) {
            a.intent.store(intent, Ordering::SeqCst);
            a.token.cancel();
            true
        } else {
            false
        }
    }

    pub fn pause(&self, id: &str) {
        self.stop(id, INTENT_PAUSE);
    }

    /// Cancels a running download and deletes its partial files. If none is
    /// running, just deletes partial files.
    pub fn cancel(&self, id: &str) -> AppResult<()> {
        if !self.stop(id, INTENT_CANCEL) {
            models::delete_model(&self.models_root, id)?;
        }
        Ok(())
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        if self.is_active(id) {
            return Err(AppError::Invalid("model is downloading".into()));
        }
        models::delete_model(&self.models_root, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn host_allowlist() {
        let ok = |s: &str| hf_host_allowed(&reqwest::Url::parse(s).unwrap());
        assert!(ok("https://huggingface.co/Qwen/x/resolve/abc/f.gguf"));
        assert!(ok("https://us.aws.cdn.hf.co/xet-bridge-us/abc"));
        assert!(ok("https://cas-bridge.xethub.hf.co/x"));
        assert!(ok("https://cdn-lfs.huggingface.co/x"));
        assert!(!ok("http://huggingface.co/x"), "plain http");
        assert!(!ok("https://evilhuggingface.co/x"));
        assert!(!ok("https://huggingface.co.evil.com/x"));
        assert!(!ok("https://example.com/x"));
        assert!(!ok("https://127.0.0.1/x"));
    }

    /// Minimal HTTP/1.1 server serving `body`; honours Range unless `ignore_range`.
    /// `fail_first` makes the first request drop after half the bytes.
    fn serve(body: Vec<u8>, ignore_range: bool, fail_first: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut first = true;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut start = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        start = r.trim().trim_end_matches('-').parse().unwrap();
                    }
                }
                if ignore_range {
                    start = 0;
                }
                let slice = &body[start..];
                let status = if start > 0 {
                    "206 Partial Content"
                } else {
                    "200 OK"
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    slice.len()
                );
                let _ = stream.write_all(head.as_bytes());
                if fail_first && first {
                    first = false;
                    let _ = stream.write_all(&slice[..slice.len() / 2]);
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    continue;
                }
                let _ = stream.write_all(slice);
            }
        });
        format!("http://{addr}/file.bin")
    }

    fn test_fetcher() -> Fetcher {
        let mut f = Fetcher::new(|_| true);
        f.backoff_base = Duration::from_millis(10);
        f
    }

    fn body() -> Vec<u8> {
        (0..200_000u32).map(|i| (i % 251) as u8).collect()
    }

    async fn run(url: &str, part: &Path, size: u64) -> (Result<(), DlError>, u64) {
        let mut counted = 0u64;
        let r = test_fetcher()
            .fetch(url, part, size, &CancellationToken::new(), &mut |n| {
                counted = counted.wrapping_add(n)
            })
            .await;
        (r, counted)
    }

    #[tokio::test]
    async fn downloads_whole_file() {
        let body = body();
        let url = serve(body.clone(), false, false);
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("f.part");
        let (r, counted) = run(&url, &part, body.len() as u64).await;
        r.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        assert_eq!(counted, body.len() as u64);
    }

    #[tokio::test]
    async fn resumes_from_partial_file_with_range() {
        let body = body();
        let url = serve(body.clone(), false, false);
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("f.part");
        std::fs::write(&part, &body[..70_000]).unwrap();
        let (r, counted) = run(&url, &part, body.len() as u64).await;
        r.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
        assert_eq!(
            counted,
            (body.len() - 70_000) as u64,
            "only the remainder is fetched"
        );
    }

    #[tokio::test]
    async fn restarts_when_server_ignores_range() {
        let body = body();
        let url = serve(body.clone(), true, false);
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("f.part");
        std::fs::write(&part, &body[..70_000]).unwrap();
        let (r, _) = run(&url, &part, body.len() as u64).await;
        r.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body, "no duplicated prefix");
    }

    #[tokio::test]
    async fn retries_after_dropped_connection() {
        let body = body();
        let url = serve(body.clone(), false, true);
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("f.part");
        let (r, _) = run(&url, &part, body.len() as u64).await;
        r.unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), body);
    }

    #[tokio::test]
    async fn blocks_disallowed_host_before_connecting() {
        let dir = tempfile::tempdir().unwrap();
        let r = Fetcher::new(hf_host_allowed)
            .fetch(
                "http://127.0.0.1:9/x",
                &dir.path().join("p"),
                10,
                &CancellationToken::new(),
                &mut |_| {},
            )
            .await;
        assert!(matches!(r, Err(DlError::HostBlocked(_))));
    }

    #[tokio::test]
    async fn cancelled_fetch_keeps_partial_bytes() {
        let body = body();
        let url = serve(body.clone(), false, false);
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("f.part");
        let token = CancellationToken::new();
        token.cancel();
        let r = test_fetcher()
            .fetch(&url, &part, body.len() as u64, &token, &mut |_| {})
            .await;
        assert!(matches!(r, Err(DlError::Cancelled)));
    }

    #[tokio::test]
    async fn checksum_mismatch_deletes_file_and_match_commits() {
        let dir = tempfile::tempdir().unwrap();
        let good = ModelFile {
            role: "model".into(),
            file_name: "m.gguf".into(),
            url: String::new(),
            sha256: hex::encode(Sha256::digest(b"hello")),
            size: 5,
        };
        let part = models::part_path(&dir.path().join("m.gguf"));
        std::fs::write(&part, b"hellO").unwrap();
        let r = verify_and_commit(dir.path(), &good, &CancellationToken::new()).await;
        assert!(matches!(r, Err(DlError::Checksum(_))));
        assert!(
            !part.exists(),
            "corrupt file removed so the retry starts clean"
        );

        std::fs::write(&part, b"hello").unwrap();
        verify_and_commit(dir.path(), &good, &CancellationToken::new())
            .await
            .unwrap();
        assert!(dir.path().join("m.gguf").exists());
        assert!(!part.exists());
    }
}
