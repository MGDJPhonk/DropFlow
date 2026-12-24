use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct HookRow {
    pub id: String,
    pub project_id: String,
    pub text: String,
    pub position: i64,
    pub created_at: String,
}

#[tauri::command]
pub fn list_hooks(project_id: String, db: State<'_, Db>) -> Result<Vec<HookRow>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT id, project_id, text, position, created_at FROM hooks WHERE project_id=?1 ORDER BY position ASC, created_at ASC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok(HookRow {
        id: r.get(0)?, project_id: r.get(1)?, text: r.get(2)?, position: r.get(3)?, created_at: r.get(4)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_hook(project_id: String, text: String, db: State<'_, Db>) -> Result<HookRow, String> {
    let text = text.trim().to_string();
    if text.is_empty() { return Err("Hook text is required".into()); }
    let conn = db::conn(&db);
    let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM hooks WHERE project_id=?1", rusqlite::params![project_id], |r| r.get(0)).unwrap_or(0);
    let id = db::new_id();
    let now = db::now();
    conn.execute("INSERT INTO hooks(id,project_id,text,position,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        rusqlite::params![id, project_id, text, pos, now]).map_err(|e| e.to_string())?;
    conn.execute("UPDATE projects SET updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), project_id]).map_err(|e| e.to_string())?;
    Ok(HookRow { id, project_id, text, position: pos, created_at: now })
}

#[tauri::command]
pub fn update_hook(id: String, text: String, db: State<'_, Db>) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() { return Err("Hook text is required".into()); }
    let conn = db::conn(&db);
    let changed = conn.execute("UPDATE hooks SET text=?1, updated_at=?2 WHERE id=?3", rusqlite::params![text, db::now(), id]).map_err(|e| e.to_string())?;
    if changed == 0 { return Err("Hook not found".into()); }
    Ok(())
}

#[tauri::command]
pub fn delete_hook(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    conn.execute("DELETE FROM hooks WHERE id=?1", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}
