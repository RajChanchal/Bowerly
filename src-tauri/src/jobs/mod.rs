//! Long-running background jobs.

pub mod analysis;
pub mod moving;

pub use moving::{FsLock, MoveManager};

use analysis::Job;
use std::sync::{Arc, Mutex};

/// Holds the current (or last finished) analysis job. One at a time.
#[derive(Default)]
pub struct AnalysisManager {
    current: Mutex<Option<Arc<Job>>>,
}

impl AnalysisManager {
    pub fn current(&self) -> Option<Arc<Job>> {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Installs `job` unless another one is still active. Returns false if busy.
    #[must_use]
    pub fn try_start(&self, job: Arc<Job>) -> bool {
        let mut slot = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|j| !j.state().is_finished()) {
            return false;
        }
        *slot = Some(job);
        true
    }

    /// Forgets a finished job (the UI's "Start over").
    pub fn clear(&self) {
        let mut slot = self.current.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(j) = slot.as_ref()
            && !j.state().is_finished()
        {
            j.cancel();
        }
        *slot = None;
    }

    pub fn with_job(&self, id: &str, f: impl FnOnce(&Job)) {
        if let Some(j) = self.current().filter(|j| j.id == id) {
            f(&j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use analysis::JobState;

    #[test]
    fn one_active_job_at_a_time() {
        let m = AnalysisManager::default();
        let sink: analysis::Sink = Arc::new(|_| {});
        let a = Job::new("a".into(), false, sink.clone());
        assert!(m.try_start(a.clone()));
        assert!(!m.try_start(Job::new("b".into(), false, sink.clone())));
        a.set_state(JobState::Completed, None);
        assert!(m.try_start(Job::new("c".into(), false, sink)));
        m.clear();
        assert!(m.current().is_none());
    }
}
