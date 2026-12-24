use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize)]
pub struct GeneratedVideo {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: String,
    pub output_path: Option<String>,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<i64>,
    pub file_size_bytes: Option<i64>,
    pub error_message: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub fn list_videos(project_id: String, db: State<'_, Db>) -> Result<Vec<GeneratedVideo>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT id,project_id,name,status,output_path,duration_ms,width,height,fps,file_size_bytes,error_message,created_at FROM generated_videos WHERE project_id=?1 ORDER BY created_at DESC LIMIT 200").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok(GeneratedVideo {
        id: r.get(0)?, project_id: r.get(1)?, name: r.get(2)?, status: r.get(3)?, output_path: r.get(4)?,
        duration_ms: r.get(5)?, width: r.get(6)?, height: r.get(7)?, fps: r.get(8)?, file_size_bytes: r.get(9)?,
        error_message: r.get(10)?, created_at: r.get(11)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
