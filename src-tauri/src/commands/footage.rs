use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use crate::db::{self, Db};
use crate::media::ffmpeg;

#[derive(Serialize, Clone)]
pub struct FootageItem {
    pub id: String,
    pub project_id: Option<String>,
    pub source: String,
    pub file_path: String,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub created_at: String,
}

fn ensure_project_footage_dir(app: &AppHandle, project_id: &str) -> Result<PathBuf, String> {
    let dir = db::app_data_dir(app)?.join("projects").join(project_id).join("footage");
    fs::create_dir_all(&dir).map_err(|e| format!("create footage dir: {e}"))?;
    Ok(dir)
}

#[tauri::command]
pub fn import_footage_file(app: AppHandle, project_id: String, source_path: String, copy_into_project: bool, db: State<'_, Db>) -> Result<FootageItem, String> {
    let src = PathBuf::from(&source_path);
    if !src.exists() { return Err("Selected footage file does not exist".into()); }
    let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("mp4").to_lowercase();
    let allowed = ["mp4","mov","webm","mkv","avi"];
    if !allowed.contains(&ext.as_str()) { return Err(format!("Unsupported video format: .{ext}")); }
    let id = db::new_id();
    let now = db::now();
    let stored_path = if copy_into_project {
        let dir = ensure_project_footage_dir(&app, &project_id)?;
        let dest = dir.join(format!("{}-footage.{}", &id[..8], ext));
        fs::copy(&src, &dest).map_err(|e| format!("copy footage: {e}"))?;
        dest.to_string_lossy().to_string()
    } else {
        src.to_string_lossy().to_string()
    };
    let duration_ms = ffmpeg::probe_duration_ms(std::path::Path::new(&stored_path));
    let conn = db::conn(&db);
    conn.execute(
        "INSERT INTO footage(id,project_id,source,file_path,original_url,pixabay_id,duration_ms,width,height,aspect_ratio,category,tags,license_info,attribution,is_shared,favorite,created_at,updated_at)
         VALUES (?1,?2,'local',?3,NULL,NULL,?4,NULL,NULL,NULL,NULL,NULL,NULL,NULL,0,0,?5,?5)",
        rusqlite::params![id, project_id, stored_path, duration_ms, now],
    ).map_err(|e| e.to_string())?;
    Ok(FootageItem { id, project_id: Some(project_id), source: "local".into(), file_path: stored_path, duration_ms, width: None, height: None, created_at: now })
}

#[tauri::command]
pub fn list_footage(project_id: String, db: State<'_, Db>) -> Result<Vec<FootageItem>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT id,project_id,source,file_path,duration_ms,width,height,created_at FROM footage WHERE project_id=?1 ORDER BY created_at DESC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok(FootageItem {
        id: r.get(0)?, project_id: r.get(1)?, source: r.get(2)?, file_path: r.get(3)?, duration_ms: r.get(4)?, width: r.get(5)?, height: r.get(6)?, created_at: r.get(7)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
