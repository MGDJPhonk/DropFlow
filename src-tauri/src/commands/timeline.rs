use serde::{Deserialize, Serialize};
use tauri::State;
use crate::db::{self, Db};
use crate::render::timeline::{self, TimelineSegment};

#[derive(Serialize, Deserialize, Clone)]
pub struct TimelineDoc {
    pub project_id: String,
    pub segments: Vec<TimelineSegment>,
    pub updated_at: String,
}

#[tauri::command]
pub fn get_timeline(project_id: String, db: State<'_, Db>) -> Result<TimelineDoc, String> {
    let conn = db::conn(&db);
    let raw: Option<String> = conn.query_row("SELECT config_json, updated_at FROM timelines WHERE project_id=?1",
        rusqlite::params![project_id], |r| r.get(0)).ok();
    let updated_at: String = conn.query_row("SELECT updated_at FROM timelines WHERE project_id=?1",
        rusqlite::params![project_id], |r| r.get(0)).unwrap_or_else(|_| db::now());
    let segments = raw.and_then(|s| serde_json::from_str::<Vec<TimelineSegment>>(&s).ok()).unwrap_or_default();
    Ok(TimelineDoc { project_id, segments, updated_at })
}

#[tauri::command]
pub fn save_timeline(project_id: String, segments: Vec<TimelineSegment>, db: State<'_, Db>) -> Result<TimelineDoc, String> {
    timeline::validate_segments(&segments)?;
    let now = db::now();
    let cfg = serde_json::to_string(&segments).map_err(|e| e.to_string())?;
    let conn = db::conn(&db);
    conn.execute(
        "INSERT INTO timelines(project_id,config_json,created_at,updated_at) VALUES (?1,?2,?3,?3)
         ON CONFLICT(project_id) DO UPDATE SET config_json=excluded.config_json, updated_at=excluded.updated_at",
        rusqlite::params![project_id, cfg, now],
    ).map_err(|e| e.to_string())?;
    Ok(TimelineDoc { project_id, segments, updated_at: now })
}

#[tauri::command]
pub fn validate_timeline(segments: Vec<TimelineSegment>) -> Result<i64, String> {
    timeline::validate_segments(&segments)?;
    Ok(timeline::total_duration_ms(&segments))
}
