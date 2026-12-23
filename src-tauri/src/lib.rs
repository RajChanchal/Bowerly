//! Bowerly core. All file-system, database and AI work lives here; the React
//! frontend only renders state and sends intents through `commands`.

pub mod access;
pub mod classify;
pub mod commands;
pub mod core;
pub mod db;
pub mod download;
pub mod error;
pub mod extract;
pub mod faces;
pub mod hardware;
pub mod inference;
pub mod jobs;
pub mod logging;
pub mod model_link;
pub mod models;
pub mod paths;
pub mod scan;
pub mod settings;
pub mod shell;
pub mod showcase;
pub mod storage;

use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            // "Reset app" finishes here, before anything in the folder is opened.
            match storage::apply_pending_reset(&data_dir) {
                Ok(Some(req)) => log::info!("app reset done (kept models: {})", req.keep_models),
                Ok(None) => {}
                Err(e) => log::error!("app reset failed: {e}"),
            }
            let store = settings::SettingsStore::load(&data_dir);
            logging::set_log_paths(store.get().log_file_paths);
            app.manage(store);
            // App Store build: reopen the folders the user gave access to before.
            app.manage(access::Access::load(&data_dir));
            let paths = paths::AppPaths::new(data_dir.clone())?;
            app.manage(Arc::new(download::DownloadManager::new(
                paths.models_dir.clone(),
            )));
            app.manage(paths);
            app.manage(inference::state::InferenceState::default());
            let db = db::Db::open(&data_dir.join("bowerly.db"))
                .map(Arc::new)
                .map_err(|e| {
                    log::error!("database unavailable: {e}");
                    e.to_string()
                });
            if let Ok(db) = &db {
                // Finish what a crash or power loss interrupted, before any UI.
                match core::reconcile::reconcile(db) {
                    Ok(r) if !r.is_empty() => log::warn!("reconciled after an interruption: {r:?}"),
                    Ok(_) => {}
                    Err(e) => log::error!("reconcile failed: {e}"),
                }
            }
            app.manage(commands::sort::DbSlot(db));
            app.manage(jobs::AnalysisManager::default());
            app.manage(jobs::MoveManager::default());
            app.manage(jobs::FsLock::default());
            app.manage(commands::showcase::ShowcaseState::default());
            app.manage(commands::faces::FaceState::default());
            shell::init(app.handle())?;
            log::info!("app data dir: {}", logging::path(&data_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            commands::app::path_kind,
            commands::app::third_party_models,
            shell::set_shell_labels,
            commands::storage::storage_info,
            commands::storage::open_data_folder,
            commands::storage::reset_app,
            commands::settings::get_settings,
            commands::settings::set_settings,
            commands::setup::get_hardware,
            commands::setup::get_model_catalog,
            commands::setup::start_model_download,
            commands::setup::pause_model_download,
            commands::setup::cancel_model_download,
            commands::setup::delete_model,
            commands::setup::link_model_files,
            commands::setup::model_self_test,
            commands::setup::engine_status,
            commands::setup::unload_engine,
            commands::categories::get_categories,
            commands::categories::categories_state,
            commands::categories::save_category,
            commands::categories::delete_category,
            commands::categories::reorder_categories,
            commands::categories::restore_default_categories,
            commands::categories::create_category_preset,
            commands::categories::rename_category_preset,
            commands::categories::activate_category_preset,
            commands::categories::delete_category_preset,
            commands::sort::start_analysis,
            commands::sort::get_analysis,
            commands::sort::pause_analysis,
            commands::sort::resume_analysis,
            commands::sort::cancel_analysis,
            commands::sort::clear_analysis,
            commands::sort::clear_classification_cache,
            commands::moves::plan_moves,
            commands::moves::start_moves,
            commands::moves::get_move_job,
            commands::moves::cancel_moves,
            commands::moves::clear_move_job,
            commands::history::list_batches,
            commands::history::get_batch,
            commands::history::batch_moves,
            commands::history::last_undoable_batch,
            commands::history::undo_preview,
            commands::history::undo_apply,
            commands::history::export_history,
            commands::history::delete_history,
            commands::history::open_batch_folder,
            commands::history::reveal_move,
            commands::showcase::showcase_list,
            commands::showcase::showcase_thumbnail,
            commands::showcase::clear_thumbnail_cache,
            commands::showcase::showcase_open,
            commands::showcase::showcase_reveal,
            commands::showcase::showcase_transfer,
            commands::showcase::get_transfer,
            commands::showcase::cancel_transfer,
            commands::showcase::open_transfer_destination,
            commands::showcase::showcase_collection,
            commands::showcase::showcase_recent_folders,
            commands::showcase::showcase_pin,
            commands::showcase::showcase_pinned,
            commands::showcase::showcase_mark_used,
            commands::showcase::showcase_forget_recent,
            commands::showcase::showcase_copy_files,
            commands::showcase::showcase_drag,
            commands::faces::face_pack_status,
            commands::faces::download_face_pack,
            commands::faces::cancel_face_pack,
            commands::faces::start_face_index,
            commands::faces::get_face_index,
            commands::faces::cancel_face_index,
            commands::faces::list_people,
            commands::faces::face_crop,
            commands::faces::rename_person,
            commands::faces::merge_people,
            commands::faces::remove_from_person,
            commands::faces::delete_face_data,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Bowerly")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // Free the model (and its GPU buffers) before process teardown.
                if let Some(state) = app.try_state::<inference::state::InferenceState>() {
                    state.unload();
                }
            }
        });
}
