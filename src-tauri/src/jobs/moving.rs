//! The move job: runs a plan on a blocking thread, streams progress events,
//! and keeps the final result for the Results screen (and window reloads).

use crate::core::mover::{MoveFailure, Progress};
use crate::jobs::analysis::JobError;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const EVENT: &str = "moves";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveState {
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveSnapshot {
    /// Also the history batch id.
    pub job_id: String,
    pub analysis_job_id: String,
    pub folder: String,
    pub state: MoveState,
    pub error: Option<JobError>,
    pub progress: Progress,
    pub failures: Vec<MoveFailure>,
    /// Already in their category folder.
    pub unchanged: u32,
    /// Left in place by the user's choice.
    pub kept: u32,
    /// A file with the category folder's name was in the way.
    pub blocked: u32,
    pub folders_created: u32,
    pub by_category: BTreeMap<String, u32>,
    /// False if nothing moved (no history entry).
    pub in_history: bool,
}

pub type Sink = Arc<dyn Fn(&MoveSnapshot) + Send + Sync>;

pub struct MoveJob {
    pub id: String,
    cancel: AtomicBool,
    snap: Mutex<MoveSnapshot>,
    sink: Sink,
}

impl MoveJob {
    pub fn new(snap: MoveSnapshot, sink: Sink) -> Arc<Self> {
        Arc::new(Self {
            id: snap.job_id.clone(),
            cancel: AtomicBool::new(false),
            snap: Mutex::new(snap),
            sink,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MoveSnapshot> {
        self.snap.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> MoveSnapshot {
        self.lock().clone()
    }

    pub fn is_finished(&self) -> bool {
        self.lock().state != MoveState::Running
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn update(&self, f: impl FnOnce(&mut MoveSnapshot)) {
        let snap = {
            let mut s = self.lock();
            f(&mut s);
            s.clone()
        };
        (self.sink)(&snap);
    }
}

/// Holds the current (or last finished) move job. One at a time.
#[derive(Default)]
pub struct MoveManager {
    current: Mutex<Option<Arc<MoveJob>>>,
}

impl MoveManager {
    pub fn current(&self) -> Option<Arc<MoveJob>> {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set(&self, job: Arc<MoveJob>) {
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
    }

    pub fn clear(&self) {
        let mut slot = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|j| j.is_finished()) {
            *slot = None;
        }
    }
}

/// Only one thing may rearrange files at a time: a move job OR an undo.
#[derive(Default, Clone)]
pub struct FsLock(Arc<AtomicBool>);

pub struct FsGuard(Arc<AtomicBool>);

impl FsLock {
    pub fn try_acquire(&self) -> Option<FsGuard> {
        self.0
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| FsGuard(self.0.clone()))
    }

    pub fn is_held(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl Drop for FsGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fs_lock_is_exclusive_and_released_on_drop() {
        let l = FsLock::default();
        let g = l.try_acquire().unwrap();
        assert!(l.try_acquire().is_none() && l.is_held());
        drop(g);
        assert!(l.try_acquire().is_some());
    }
}
