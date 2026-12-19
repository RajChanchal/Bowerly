//! App-wide engine slot: at most one model loaded at a time, loaded lazily
//! and swapped when the active model changes.

use super::{EngineHandle, EngineOptions, InferenceError};
use crate::models::{self, Catalog};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct InferenceState {
    slot: Mutex<Option<(String, Arc<EngineHandle>)>>,
    /// Serialises loads so two callers never load the same model twice.
    loading: tokio::sync::Mutex<()>,
}

impl InferenceState {
    pub fn loaded_model(&self) -> Option<(String, Arc<EngineHandle>)> {
        self.slot.lock().expect("poisoned").clone()
    }

    /// Returns the engine for `model_id`, loading it (off the async runtime) if needed.
    pub async fn ensure(
        &self,
        models_root: &Path,
        model_id: &str,
    ) -> Result<Arc<EngineHandle>, InferenceError> {
        let _guard = self.loading.lock().await;
        if let Some((id, engine)) = self.loaded_model()
            && id == model_id
        {
            return Ok(engine);
        }
        self.unload(); // free the old model's memory before loading the next
        let model = Catalog::bundled()
            .get(model_id)
            .map_err(|e| InferenceError::Load(e.to_string()))?
            .clone();
        if models::install_state(models_root, &model) != models::InstallState::Installed {
            return Err(InferenceError::Load(format!(
                "model {model_id} is not installed"
            )));
        }
        // Bowerly's own copy, or files linked from elsewhere on the computer.
        let file =
            |role: &str| models::file_path(models_root, &model, role).expect("validated catalog");
        let opts = EngineOptions::new(file("model"), file("mmproj"));
        let engine = tauri::async_runtime::spawn_blocking(move || EngineHandle::spawn(opts))
            .await
            .map_err(|e| InferenceError::Load(e.to_string()))??;
        let engine = Arc::new(engine);
        *self.slot.lock().expect("poisoned") = Some((model_id.to_string(), engine.clone()));
        Ok(engine)
    }

    /// Drops our handle. If nothing else holds it, this blocks until the
    /// model is freed (see `EngineHandle`'s Drop).
    pub fn unload(&self) {
        let taken = self.slot.lock().expect("poisoned").take();
        drop(taken);
    }
}
