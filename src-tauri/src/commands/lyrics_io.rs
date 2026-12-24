use serde::Serialize;
use tauri::State;
use crate::db::Db;

#[derive(Serialize)]
pub struct ExportResult { pub path: String, pub bytes: usize }

#[tauri::command]
pub fn export_srt_file(project_id: String, path: String, db: State<'_, Db>) -> Result<ExportResult, String> {
    let content = super::lyrics::export_srt(project_id, db)?;
    let bytes = content.as_bytes().len();
    std::fs::write(&path, content).map_err(|e| format!("write SRT: {e}"))?;
    Ok(ExportResult { path, bytes })
}

#[tauri::command]
pub fn import_srt_file(project_id: String, path: String, db: State<'_, Db>) -> Result<super::lyrics::LyricsDoc, String> {
    let content = std::fs::read_to_string(&path).map_err(|e| format!("read SRT: {e}"))?;
    super::lyrics::import_srt(project_id, content, db)
}
