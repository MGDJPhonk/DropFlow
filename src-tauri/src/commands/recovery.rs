use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct AutosaveState {
    pub project_id: String,
    pub key: String,
    pub value: String,
    pub updated_at: String,
}

#[tauri::command]
pub fn save_autosave(project_id: String, key: String, value: String, db: State<'_, Db>) -> Result<(), String> {
    if key.len() > 60 || value.len() > 2_000_000 {
        return Err("Autosave payload too large".into());
    }
    let id = format!("autosave:{project_id}:{key}");
    let now = db::now();
    db::set_setting(&db::conn(&db), &id, &serde_json::to_string(&value).map_err(|e| e.to_string())?)?;
    let _ = now;
    Ok(())
}

#[tauri::command]
pub fn get_autosave(project_id: String, key: String, db: State<'_, Db>) -> Result<Option<AutosaveState>, String> {
    let id = format!("autosave:{project_id}:{key}");
    let conn = db::conn(&db);
    let raw: Option<String> = conn.query_row("SELECT value, updated_at FROM settings WHERE key=?1",
        rusqlite::params![id], |r| r.get(0)).ok();
    let updated_at: String = conn.query_row("SELECT updated_at FROM settings WHERE key=?1",
        rusqlite::params![id], |r| r.get(1)).unwrap_or_default();
    let value = raw.and_then(|v| serde_json::from_str::<String>(&v).ok());
    Ok(value.map(|value| AutosaveState { project_id, key, value, updated_at }))
}

#[tauri::command]
pub fn clear_autosave(project_id: String, key: String, db: State<'_, Db>) -> Result<(), String> {
    let id = format!("autosave:{project_id}:{key}");
    db::conn(&db).execute("DELETE FROM settings WHERE key=?1", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize)]
pub struct MissingMediaReport {
    pub audio_sources: Vec<String>,
    pub footage: Vec<String>,
    pub generated_videos: Vec<String>,
}

#[tauri::command]
pub fn find_missing_media(project_id: String, db: State<'_, Db>) -> Result<MissingMediaReport, String> {
    let conn = db::conn(&db);
    let mut report = MissingMediaReport { audio_sources: Vec::new(), footage: Vec::new(), generated_videos: Vec::new() };
    let mut stmt = conn.prepare("SELECT id, file_path FROM audio_sources WHERE project_id=?1").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
    for r in rows {
        let (id, path) = r.map_err(|e| e.to_string())?;
        if !std::path::Path::new(&path).exists() { report.audio_sources.push(id); }
    }
    let mut stmt = conn.prepare("SELECT id, file_path FROM footage WHERE project_id=?1").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
    for r in rows {
        let (id, path) = r.map_err(|e| e.to_string())?;
        if !std::path::Path::new(&path).exists() { report.footage.push(id); }
    }
    let mut stmt = conn.prepare("SELECT id, output_path FROM generated_videos WHERE project_id=?1 AND output_path IS NOT NULL").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))).map_err(|e| e.to_string())?;
    for r in rows {
        let (id, path) = r.map_err(|e| e.to_string())?;
        if let Some(p) = path {
            if !std::path::Path::new(&p).exists() { report.generated_videos.push(id); }
        }
    }
    Ok(report)
}

#[tauri::command]
pub fn relink_media(project_id: String, kind: String, id: String, new_path: String, db: State<'_, Db>) -> Result<(), String> {
    if !std::path::Path::new(&new_path).exists() { return Err("Selected file does not exist".into()); }
    let table = match kind.as_str() {
        "audio" => "audio_sources",
        "footage" => "footage",
        "video" => "generated_videos",
        _ => return Err("Media kind must be audio, footage, or video".into()),
    };
    let sql = format!("UPDATE {table} SET file_path=?1, updated_at=?2 WHERE id=?3 AND project_id=?4");
    let col = if table == "generated_videos" { "output_path" } else { "file_path" };
    let sql = sql.replace("SET file_path=", &format!("SET {col}="));
    db::conn(&db).execute(&sql, rusqlite::params![new_path, db::now(), id, project_id]).map_err(|e| e.to_string())?;
    Ok(())
}
