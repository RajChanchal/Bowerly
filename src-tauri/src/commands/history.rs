//! History and undo commands.

use super::moves::db_of;
use super::sort::DbSlot;
use crate::core::undo::{self, UndoChoice, UndoPreview, UndoResult};
use crate::db::Db;
use crate::db::history::{BatchQuery, BatchSummary, MoveRow};
use crate::error::{AppError, AppResult};
use crate::jobs::moving::FsLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UndoTarget {
    Batch { batch_id: String },
    File { move_id: i64 },
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))?
}

fn rows_for(db: &Db, target: &UndoTarget) -> AppResult<Vec<MoveRow>> {
    Ok(match target {
        UndoTarget::Batch { batch_id } => db.undoable_moves(batch_id)?,
        UndoTarget::File { move_id } => match db.get_move(*move_id)? {
            Some(r) if r.status == "moved" => vec![r],
            _ => return Err(AppError::coded("notUndoable", "this file can't be undone")),
        },
    })
}

#[tauri::command]
pub async fn list_batches(
    db: State<'_, DbSlot>,
    mut query: BatchQuery,
) -> AppResult<Vec<BatchSummary>> {
    let db = db_of(&db)?;
    query.limit = Some(query.limit.unwrap_or(50).min(500));
    query.id = None;
    blocking(move || Ok(db.list_batches(&query)?)).await
}

#[tauri::command]
pub async fn get_batch(db: State<'_, DbSlot>, batch_id: String) -> AppResult<Option<BatchSummary>> {
    let db = db_of(&db)?;
    blocking(move || Ok(db.batch_summary(&batch_id)?)).await
}

#[tauri::command]
pub async fn batch_moves(
    db: State<'_, DbSlot>,
    batch_id: String,
    search: Option<String>,
) -> AppResult<Vec<MoveRow>> {
    let db = db_of(&db)?;
    blocking(move || Ok(db.batch_moves(&batch_id, search.as_deref())?)).await
}

#[tauri::command]
pub async fn last_undoable_batch(db: State<'_, DbSlot>) -> AppResult<Option<BatchSummary>> {
    let db = db_of(&db)?;
    blocking(move || {
        Ok(match db.last_undoable_batch()? {
            Some(id) => db.batch_summary(&id)?,
            None => None,
        })
    })
    .await
}

/// Checks every file of the target before anything is restored.
#[tauri::command]
pub async fn undo_preview(db: State<'_, DbSlot>, target: UndoTarget) -> AppResult<UndoPreview> {
    let db = db_of(&db)?;
    blocking(move || Ok(undo::preflight(&rows_for(&db, &target)?))).await
}

#[tauri::command]
pub async fn undo_apply(
    db: State<'_, DbSlot>,
    lock: State<'_, FsLock>,
    target: UndoTarget,
    choices: HashMap<i64, UndoChoice>,
) -> AppResult<UndoResult> {
    let db = db_of(&db)?;
    let guard = lock
        .try_acquire()
        .ok_or_else(|| AppError::coded("busy", "files are already being moved or restored"))?;
    blocking(move || {
        let _guard = guard;
        let rows = rows_for(&db, &target)?;
        let res = undo::execute(&db, &rows, &choices, &mut |_, _| {})?;
        log::info!(
            "undo: restored {}, renamed {}, skipped {}, missing {}, failed {}",
            res.restored,
            res.renamed,
            res.skipped,
            res.missing,
            res.failed.len()
        );
        Ok(res)
    })
    .await
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Csv,
    Json,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonExport {
    format: &'static str,
    version: u32,
    batches: Vec<JsonBatch>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonBatch {
    #[serde(flatten)]
    batch: BatchSummary,
    moves: Vec<MoveRow>,
}

/// One CSV field: always quoted; a leading `= + - @` is neutralised so a
/// crafted file name can't become a spreadsheet formula.
fn csv_field(s: &str) -> String {
    let guarded = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

pub fn to_csv(rows: &[MoveRow]) -> String {
    let mut out = String::from("\u{feff}"); // BOM: spreadsheet apps then read UTF-8 (Sindhi) correctly
    out += "id,batchId,fileName,originalFileName,movedFrom,movedTo,fileExt,fileKind,fileSize,category,aiConfidence,fileHash,duplicateAction,movedAt,status,undoneAt\r\n";
    for r in rows {
        let cols = [
            r.id.to_string(),
            csv_field(&r.batch_id),
            csv_field(&r.file_name),
            csv_field(&r.original_file_name),
            csv_field(&r.moved_from),
            csv_field(&r.moved_to),
            csv_field(r.file_ext.as_deref().unwrap_or("")),
            csv_field(&r.file_kind),
            r.file_size.to_string(),
            csv_field(&r.category),
            r.ai_confidence
                .map(|c| format!("{c:.3}"))
                .unwrap_or_default(),
            csv_field(&r.file_hash),
            csv_field(&r.duplicate_action),
            csv_field(&r.moved_at),
            csv_field(&r.status),
            csv_field(r.undone_at.as_deref().unwrap_or("")),
        ];
        out += &cols.join(",");
        out += "\r\n";
    }
    out
}

/// Writes the whole history to `path` (picked by the user in a save dialog).
#[tauri::command]
pub async fn export_history(
    db: State<'_, DbSlot>,
    path: String,
    format: ExportFormat,
) -> AppResult<u32> {
    let db = db_of(&db)?;
    let path = PathBuf::from(path);
    let ext_ok = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        e.eq_ignore_ascii_case(match format {
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        })
    });
    if !path.is_absolute() || !ext_ok {
        return Err(AppError::Invalid(
            "export path must be an absolute .csv/.json file".into(),
        ));
    }
    blocking(move || {
        let rows = db.all_moves()?;
        let n = rows.len() as u32;
        let bytes = match format {
            ExportFormat::Csv => to_csv(&rows).into_bytes(),
            ExportFormat::Json => {
                let mut by_batch: HashMap<String, Vec<MoveRow>> = HashMap::new();
                for r in rows {
                    by_batch.entry(r.batch_id.clone()).or_default().push(r);
                }
                let batches = db
                    .list_batches(&BatchQuery {
                        limit: Some(u32::MAX),
                        ..Default::default()
                    })?
                    .into_iter()
                    .map(|b| JsonBatch {
                        moves: by_batch.remove(&b.id).unwrap_or_default(),
                        batch: b,
                    })
                    .collect();
                serde_json::to_vec_pretty(&JsonExport {
                    format: "bowerly-history",
                    version: 1,
                    batches,
                })?
            }
        };
        let tmp = path.with_extension("bowerly-tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &path)?; // the save dialog already confirmed replacing
        Ok(n)
    })
    .await
}

/// Opens a sorted batch's folder in Finder/Explorer. Takes an id, not a
/// path, so the WebView can only open folders Bowerly itself sorted.
#[tauri::command]
pub async fn open_batch_folder(
    app: tauri::AppHandle,
    db: State<'_, DbSlot>,
    batch_id: String,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let db = db_of(&db)?;
    let b = blocking(move || Ok(db.batch_summary(&batch_id)?))
        .await?
        .ok_or_else(|| AppError::coded("notFound", "no such batch"))?;
    app.opener()
        .open_path(&b.source_folder, None::<&str>)
        .map_err(|_| AppError::coded("folderNotFound", "the folder no longer exists"))
}

/// Shows a moved file where it is now (or where it was restored to).
#[tauri::command]
pub async fn reveal_move(
    app: tauri::AppHandle,
    db: State<'_, DbSlot>,
    move_id: i64,
) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let db = db_of(&db)?;
    let row = blocking(move || Ok(db.get_move(move_id)?))
        .await?
        .ok_or_else(|| AppError::coded("notFound", "no such file"))?;
    let path = match row.status.as_str() {
        "undone" => row.restored_to.unwrap_or(row.moved_from),
        _ => row.moved_to,
    };
    if !std::path::Path::new(&path).exists() {
        return Err(AppError::coded(
            "fileMissing",
            "the file is no longer there",
        ));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| AppError::Invalid(e.to_string()))
}

/// Forgets all finished batches. Files stay where they are.
#[tauri::command]
pub async fn delete_history(db: State<'_, DbSlot>, lock: State<'_, FsLock>) -> AppResult<u32> {
    let db: Arc<Db> = db_of(&db)?;
    let guard = lock
        .try_acquire()
        .ok_or_else(|| AppError::coded("busy", "files are being moved or restored"))?;
    blocking(move || {
        let _guard = guard;
        Ok(db.delete_history()? as u32)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_guards_formulas() {
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_field("=cmd|calc"), "\"'=cmd|calc\"");
        assert_eq!(csv_field("سنڌ,1.txt"), "\"سنڌ,1.txt\"");
        let row = MoveRow {
            id: 1,
            batch_id: "b".into(),
            file_name: "x, y.txt".into(),
            original_file_name: "x, y.txt".into(),
            moved_from: "/a".into(),
            moved_to: "/b".into(),
            file_ext: None,
            file_kind: "other".into(),
            file_size: 3,
            file_mtime_ms: None,
            file_hash: "h".into(),
            category: "c".into(),
            ai_confidence: Some(0.5),
            duplicate_action: "none".into(),
            moved_at: "t".into(),
            status: "moved".into(),
            restored_to: None,
            undone_at: None,
        };
        let csv = to_csv(&[row]);
        assert!(csv.starts_with('\u{feff}'));
        assert_eq!(csv.lines().count(), 2);
        assert!(csv.contains("\"x, y.txt\""));
        assert!(csv.contains(",0.500,"));
    }
}
