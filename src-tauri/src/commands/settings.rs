use crate::error::AppResult;
use crate::settings::{Settings, SettingsStore};
use tauri::State;

#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.get()
}

#[tauri::command]
pub fn set_settings(store: State<'_, SettingsStore>, settings: Settings) -> AppResult<Settings> {
    store.set(settings)
}
