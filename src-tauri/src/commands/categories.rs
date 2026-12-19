//! Categories page: the user's categories and presets (stored in the database).
//! Every edit returns the new state, so the page never re-fetches.

use super::moves::db_of;
use super::sort::DbSlot;
use crate::classify::categories::{CategorySet, Method};
use crate::db::categories::{CategoriesState, CategoryError, CategoryInput};
use crate::error::{AppError, AppResult};
use tauri::State;

impl From<CategoryError> for AppError {
    fn from(e: CategoryError) -> Self {
        match e {
            CategoryError::Rule(code, msg) => AppError::coded(code, msg),
            CategoryError::Db(e) => AppError::Db(e),
        }
    }
}

/// The categories a sort runs with. Falls back to the shipped set when the
/// database can't be used, so sorting still works.
pub fn active_set(slot: &DbSlot) -> CategorySet {
    match slot.0.as_ref().map(|db| db.active_categories()) {
        Ok(Ok(set)) => set,
        Ok(Err(e)) => {
            log::warn!("using the shipped categories: {e}");
            CategorySet::bundled_default()
        }
        Err(_) => CategorySet::bundled_default(),
    }
}

#[tauri::command]
pub fn get_categories(db: State<'_, DbSlot>) -> CategorySet {
    active_set(&db)
}

fn state(db: &DbSlot) -> AppResult<CategoriesState> {
    Ok(db_of(db)?.categories_state()?)
}

#[tauri::command]
pub fn categories_state(db: State<'_, DbSlot>) -> AppResult<CategoriesState> {
    state(&db)
}

#[tauri::command]
pub fn save_category(db: State<'_, DbSlot>, input: CategoryInput) -> AppResult<CategoriesState> {
    db_of(&db)?.save_category(input)?;
    state(&db)
}

#[tauri::command]
pub fn delete_category(db: State<'_, DbSlot>, id: String) -> AppResult<CategoriesState> {
    db_of(&db)?.delete_category(&id)?;
    state(&db)
}

#[tauri::command]
pub fn reorder_categories(
    db: State<'_, DbSlot>,
    method: Method,
    ids: Vec<String>,
) -> AppResult<CategoriesState> {
    db_of(&db)?.reorder_categories(method, &ids)?;
    state(&db)
}

#[tauri::command]
pub fn restore_default_categories(db: State<'_, DbSlot>) -> AppResult<CategoriesState> {
    db_of(&db)?.restore_default_categories()?;
    state(&db)
}

#[tauri::command]
pub fn create_category_preset(db: State<'_, DbSlot>, name: String) -> AppResult<CategoriesState> {
    db_of(&db)?.create_category_preset(&name)?;
    state(&db)
}

#[tauri::command]
pub fn rename_category_preset(
    db: State<'_, DbSlot>,
    id: i64,
    name: String,
) -> AppResult<CategoriesState> {
    db_of(&db)?.rename_category_preset(id, &name)?;
    state(&db)
}

#[tauri::command]
pub fn activate_category_preset(db: State<'_, DbSlot>, id: i64) -> AppResult<CategoriesState> {
    db_of(&db)?.activate_category_preset(id)?;
    state(&db)
}

#[tauri::command]
pub fn delete_category_preset(db: State<'_, DbSlot>, id: i64) -> AppResult<CategoriesState> {
    db_of(&db)?.delete_category_preset(id)?;
    state(&db)
}
