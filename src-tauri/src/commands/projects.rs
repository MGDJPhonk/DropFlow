use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub artist_name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub audio_count: i64,
    pub video_count: i64,
}

#[derive(Serialize)]
pub struct AudioSource {
    pub id: String,
    pub project_id: String,
    pub role: String,
    pub label: String,
    pub file_path: String,
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct Hook {
    pub id: String,
    pub project_id: String,
    pub text: String,
    pub position: i64,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct ProjectDetail {
    pub id: String,
    pub name: String,
    pub artist_name: Option<String>,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub audio_sources: Vec<AudioSource>,
    pub hooks: Vec<Hook>,
}

#[tauri::command]
pub fn list_projects(db: State<'_, Db>) -> Result<Vec<ProjectSummary>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.artist_name, p.created_at, p.updated_at,
                (SELECT COUNT(*) FROM audio_sources a WHERE a.project_id = p.id) as audio_count,
                (SELECT COUNT(*) FROM generated_videos v WHERE v.project_id = p.id) as video_count
         FROM projects p ORDER BY p.updated_at DESC"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| {
        Ok(ProjectSummary {
            id: r.get(0)?, name: r.get(1)?, artist_name: r.get(2)?,
            created_at: r.get(3)?, updated_at: r.get(4)?,
            audio_count: r.get(5)?, video_count: r.get(6)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_project(name: String, artist_name: Option<String>, db: State<'_, Db>) -> Result<ProjectSummary, String> {
    let name = name.trim().to_string();
    if name.is_empty() { return Err("Project name is required".into()); }
    let artist_name = artist_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let conn = db::conn(&db);
    let id = db::new_id();
    let now = db::now();
    conn.execute(
        "INSERT INTO projects(id, name, artist_name, description, created_at, updated_at) VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
        rusqlite::params![id, name, artist_name, now, now],
    ).map_err(|e| e.to_string())?;
    Ok(ProjectSummary { id, name, artist_name, created_at: now.clone(), updated_at: now, audio_count: 0, video_count: 0 })
}

#[tauri::command]
pub fn get_project(id: String, db: State<'_, Db>) -> Result<ProjectDetail, String> {
    let conn = db::conn(&db);
    let (pid, name, artist_name, description, created_at, updated_at) = conn.query_row(
        "SELECT id, name, artist_name, description, created_at, updated_at FROM projects WHERE id=?1",
        rusqlite::params![id],
        |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?, r.get::<_,Option<String>>(2)?, r.get::<_,Option<String>>(3)?, r.get::<_,String>(4)?, r.get::<_,String>(5)?))
    ).map_err(|_| "Project not found".to_string())?;

    let mut astmt = conn.prepare("SELECT id, project_id, role, label, file_path, duration_ms, sample_rate, channels, created_at FROM audio_sources WHERE project_id=?1 ORDER BY created_at DESC").map_err(|e| e.to_string())?;
    let audio_sources = astmt.query_map(rusqlite::params![pid], |r| Ok(AudioSource {
        id: r.get(0)?, project_id: r.get(1)?, role: r.get(2)?, label: r.get(3)?, file_path: r.get(4)?,
        duration_ms: r.get(5)?, sample_rate: r.get(6)?, channels: r.get(7)?, created_at: r.get(8)?,
    })).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;

    let mut hstmt = conn.prepare("SELECT id, project_id, text, position, created_at FROM hooks WHERE project_id=?1 ORDER BY position ASC, created_at ASC").map_err(|e| e.to_string())?;
    let hooks = hstmt.query_map(rusqlite::params![pid], |r| Ok(Hook {
        id: r.get(0)?, project_id: r.get(1)?, text: r.get(2)?, position: r.get(3)?, created_at: r.get(4)?,
    })).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;

    Ok(ProjectDetail { id: pid, name, artist_name, description, created_at, updated_at, audio_sources, hooks })
}

#[tauri::command]
pub fn update_project(id: String, name: String, artist_name: Option<String>, description: Option<String>, db: State<'_, Db>) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() { return Err("Project name is required".into()); }
    let artist_name = artist_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let description = description.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let conn = db::conn(&db);
    let changed = conn.execute(
        "UPDATE projects SET name=?1, artist_name=?2, description=?3, updated_at=?4 WHERE id=?5",
        rusqlite::params![name, artist_name, description, db::now(), id],
    ).map_err(|e| e.to_string())?;
    if changed == 0 { return Err("Project not found".into()); }
    Ok(())
}

#[tauri::command]
pub fn delete_project(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    let changed = conn.execute("DELETE FROM projects WHERE id=?1", rusqlite::params![id]).map_err(|e| e.to_string())?;
    if changed == 0 { return Err("Project not found".into()); }
    Ok(())
}
