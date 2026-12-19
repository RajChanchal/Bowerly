//! The analysis job: scan → (hash, extract/decode, classify) per file with
//! bounded concurrency, pause/resume/cancel, and progress events. Nothing is
//! moved here; the result is the dry-run plan the user reviews (M5 moves).
//!
//! Model inference is serialised by the engine thread; `concurrency` lets
//! hashing, decoding and text extraction of the next files overlap with it.

use crate::classify::{self, AnalyzeCtx, AnalyzedFile, Classifier, CurrentFile};
use crate::scan::{self, ScanOptions, ScanResult, SkipReason, Skipped};
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

pub const EVENT: &str = "analysis";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Scanning,
    /// Loading the AI model into memory.
    Loading,
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

impl JobState {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobError {
    pub code: String,
    pub message: String,
}

/// Events streamed to the UI. Items arrive one by one; `Snapshot` (via the
/// `get_analysis` command) rebuilds the whole picture after a remount.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AnalysisEvent {
    State {
        job_id: String,
        state: JobState,
        error: Option<JobError>,
    },
    Scanned {
        job_id: String,
        total: u32,
        skipped: Vec<Skipped>,
        skipped_counts: BTreeMap<SkipReason, u64>,
    },
    Current {
        job_id: String,
        file: CurrentFile,
    },
    Item {
        job_id: String,
        item: AnalyzedFile,
    },
    /// A file that disappeared or became unreadable after the scan.
    Skip {
        job_id: String,
        skipped: Skipped,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub job_id: String,
    pub folder: String,
    pub include_subfolders: bool,
    pub state: JobState,
    pub error: Option<JobError>,
    pub total: u32,
    pub items: Vec<AnalyzedFile>,
    pub skipped: Vec<Skipped>,
    pub skipped_counts: BTreeMap<SkipReason, u64>,
    pub current: Option<CurrentFile>,
    pub model_id: Option<String>,
    /// False = "sort by file type" (no AI model).
    pub use_ai: bool,
}

pub type Sink = Arc<dyn Fn(AnalysisEvent) + Send + Sync>;

pub struct Job {
    pub id: String,
    cancel: CancellationToken,
    pause: watch::Sender<bool>,
    snap: Mutex<Snapshot>,
    sink: Sink,
}

impl Job {
    pub fn new(folder: String, include_subfolders: bool, sink: Sink) -> Arc<Self> {
        let id = blake3::hash(format!("{folder}{:?}", std::time::SystemTime::now()).as_bytes())
            .to_hex()[..16]
            .to_string();
        Arc::new(Self {
            cancel: CancellationToken::new(),
            pause: watch::channel(false).0,
            snap: Mutex::new(Snapshot {
                job_id: id.clone(),
                folder,
                include_subfolders,
                state: JobState::Scanning,
                error: None,
                total: 0,
                items: vec![],
                skipped: vec![],
                skipped_counts: BTreeMap::new(),
                current: None,
                model_id: None,
                use_ai: true,
            }),
            id,
            sink,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Snapshot> {
        self.snap.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().clone()
    }

    pub fn set_use_ai(&self, use_ai: bool) {
        self.lock().use_ai = use_ai;
    }

    pub fn state(&self) -> JobState {
        self.lock().state
    }

    pub fn set_state(&self, state: JobState, error: Option<JobError>) {
        {
            let mut s = self.lock();
            if s.state.is_finished() {
                return; // terminal states are final
            }
            s.state = state;
            s.error = error.clone();
            if state.is_finished() {
                s.current = None;
            }
        }
        (self.sink)(AnalysisEvent::State {
            job_id: self.id.clone(),
            state,
            error,
        });
    }

    pub fn fail(&self, code: &str, message: impl Into<String>) {
        self.set_state(
            JobState::Failed,
            Some(JobError {
                code: code.into(),
                message: message.into(),
            }),
        );
    }

    pub fn pause(&self) {
        if self.state() == JobState::Running {
            self.pause.send_replace(true);
            self.set_state(JobState::Paused, None);
        }
    }

    pub fn resume(&self) {
        if self.state() == JobState::Paused {
            self.pause.send_replace(false);
            self.set_state(JobState::Running, None);
        }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        self.pause.send_replace(false);
    }

    pub async fn cancelled(&self) {
        self.cancel.cancelled().await
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    fn record_scan(&self, scan: &ScanResult) {
        let mut s = self.lock();
        s.total = scan.files.len() as u32;
        s.skipped = scan.skipped.clone();
        s.skipped_counts = scan.skipped_counts.clone();
        drop(s);
        (self.sink)(AnalysisEvent::Scanned {
            job_id: self.id.clone(),
            total: scan.files.len() as u32,
            skipped: scan.skipped.clone(),
            skipped_counts: scan.skipped_counts.clone(),
        });
    }

    fn record_current(&self, file: CurrentFile) {
        self.lock().current = Some(file.clone());
        (self.sink)(AnalysisEvent::Current {
            job_id: self.id.clone(),
            file,
        });
    }

    fn record_item(&self, item: AnalyzedFile) {
        self.lock().items.push(item.clone());
        (self.sink)(AnalysisEvent::Item {
            job_id: self.id.clone(),
            item,
        });
    }

    fn record_skip(&self, skipped: Skipped) {
        {
            let mut s = self.lock();
            *s.skipped_counts.entry(skipped.reason).or_default() += 1;
            s.skipped.push(skipped.clone());
        }
        (self.sink)(AnalysisEvent::Skip {
            job_id: self.id.clone(),
            skipped,
        });
    }

    /// Waits while paused. Returns false if cancelled.
    async fn gate(&self) -> bool {
        let mut rx = self.pause.subscribe();
        loop {
            if self.cancel.is_cancelled() {
                return false;
            }
            if !*rx.borrow_and_update() {
                return true;
            }
            tokio::select! {
                _ = self.cancel.cancelled() => return false,
                r = rx.changed() => if r.is_err() { return false },
            }
        }
    }
}

/// Step 1: scan (blocking, off the async runtime).
pub async fn scan_step(job: &Arc<Job>, root: PathBuf, opts: ScanOptions) -> Option<ScanResult> {
    let scan = tokio::task::spawn_blocking(move || scan::scan(&root, &opts))
        .await
        .ok()?;
    if job.is_cancelled() {
        job.set_state(JobState::Cancelled, None);
        return None;
    }
    job.record_scan(&scan);
    Some(scan)
}

/// Step 2: classify every file. The model must already be loaded.
pub async fn classify_step<C: Classifier>(
    job: &Arc<Job>,
    scan: ScanResult,
    ctx: Arc<AnalyzeCtx<C>>,
    concurrency: usize,
) {
    job.lock().model_id = Some(ctx.classifier.model_id().to_string());
    job.set_state(JobState::Running, None);
    let on_current = {
        let job = job.clone();
        move |f: CurrentFile| job.record_current(f)
    };
    let on_current = Arc::new(on_current);
    let mut stream = futures_util::stream::iter(scan.files.into_iter().enumerate())
        .map(|(i, file)| {
            let (job, ctx, on_current) = (job.clone(), ctx.clone(), on_current.clone());
            async move {
                if !job.gate().await {
                    return;
                }
                let work = classify::analyze(i as u32, &file, &ctx, on_current.as_ref());
                tokio::select! {
                    _ = job.cancel.cancelled() => {}
                    r = work => match r {
                        Ok(item) if !job.is_cancelled() => job.record_item(item),
                        Ok(_) => {}
                        Err(reason) => job.record_skip(Skipped { rel_path: file.rel_path.clone(), reason, is_dir: false }),
                    }
                }
            }
        })
        .buffer_unordered(concurrency.clamp(1, 16));
    while stream.next().await.is_some() {}
    let state = if job.is_cancelled() {
        JobState::Cancelled
    } else {
        JobState::Completed
    };
    job.set_state(state, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::tests::{MockClassifier, ctx, write_png};
    use std::time::Duration;

    fn collecting_sink() -> (Sink, Arc<Mutex<Vec<AnalysisEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let e = events.clone();
        (Arc::new(move |ev| e.lock().unwrap().push(ev)), events)
    }

    fn folder(n_images: usize) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for i in 0..n_images {
            write_png(&d.path().join(format!("img{i:02}.png")), 32 + i as u32, 32);
        }
        std::fs::write(d.path().join("song.mp3"), "x").unwrap();
        std::fs::write(d.path().join(".hidden"), "x").unwrap();
        d
    }

    fn opts() -> ScanOptions {
        ScanOptions {
            settle_time: Duration::ZERO,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn runs_to_completion_and_emits_events() {
        let d = folder(5);
        let (sink, events) = collecting_sink();
        let job = Job::new(d.path().to_string_lossy().into(), false, sink);
        let scan = scan_step(&job, d.path().into(), opts()).await.unwrap();
        classify_step(
            &job,
            scan,
            Arc::new(ctx(MockClassifier::new("photos", 0.9, "x", 0.9), None)),
            3,
        )
        .await;
        let s = job.snapshot();
        assert_eq!(s.state, JobState::Completed);
        assert_eq!((s.total, s.items.len()), (6, 6));
        assert_eq!(s.skipped_counts[&SkipReason::Hidden], 1);
        assert_eq!(s.model_id.as_deref(), Some("mock"));
        let mut ids: Vec<u32> = s.items.iter().map(|i| i.id).collect();
        ids.sort();
        assert_eq!(ids, (0..6).collect::<Vec<_>>());
        let ev = events.lock().unwrap();
        assert!(matches!(
            ev.first(),
            Some(AnalysisEvent::Scanned { total: 6, .. })
        ));
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, AnalysisEvent::Item { .. }))
                .count(),
            6
        );
        assert_eq!(
            ev.iter()
                .filter(|e| matches!(e, AnalysisEvent::Current { .. }))
                .count(),
            5,
            "mp3 needs no model"
        );
        assert!(matches!(
            ev.last(),
            Some(AnalysisEvent::State {
                state: JobState::Completed,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn cancel_stops_early_and_is_final() {
        let d = folder(40);
        let (sink, _) = collecting_sink();
        let job = Job::new("x".into(), false, sink);
        let scan = scan_step(&job, d.path().into(), opts()).await.unwrap();
        job.pause();
        assert_eq!(
            job.state(),
            JobState::Scanning,
            "pause only applies while running"
        );
        let runner = {
            let job = job.clone();
            tokio::spawn(async move {
                classify_step(
                    &job,
                    scan,
                    Arc::new(ctx(MockClassifier::new("photos", 0.9, "x", 0.9), None)),
                    1,
                )
                .await
            })
        };
        // Pause as soon as it is running, then cancel while paused.
        while job.state() != JobState::Running {
            tokio::task::yield_now().await;
        }
        job.pause();
        assert_eq!(job.state(), JobState::Paused);
        let done_while_paused = job.snapshot().items.len();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            job.snapshot().items.len() <= done_while_paused + 1,
            "at most the in-flight file finishes"
        );
        job.cancel();
        runner.await.unwrap();
        let s = job.snapshot();
        assert_eq!(s.state, JobState::Cancelled);
        assert!(s.items.len() < 41);
        job.resume();
        job.set_state(JobState::Running, None);
        assert_eq!(job.state(), JobState::Cancelled, "terminal state sticks");
    }

    #[tokio::test]
    async fn resume_finishes() {
        let d = folder(6);
        let (sink, _) = collecting_sink();
        let job = Job::new("x".into(), false, sink);
        let scan = scan_step(&job, d.path().into(), opts()).await.unwrap();
        let runner = {
            let job = job.clone();
            tokio::spawn(async move {
                classify_step(
                    &job,
                    scan,
                    Arc::new(ctx(MockClassifier::new("photos", 0.9, "x", 0.9), None)),
                    2,
                )
                .await
            })
        };
        while job.state() != JobState::Running {
            tokio::task::yield_now().await;
        }
        job.pause();
        tokio::time::sleep(Duration::from_millis(20)).await;
        job.resume();
        runner.await.unwrap();
        assert_eq!(job.snapshot().items.len(), 7);
        assert_eq!(job.state(), JobState::Completed);
    }
}
