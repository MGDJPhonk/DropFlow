use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct CalendarEntry {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub platform: Option<String>,
    pub status: String,
    pub scheduled_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub fn list_calendar_entries(db: State<'_, Db>) -> Result<Vec<CalendarEntry>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT id, project_id, title, platform, status, scheduled_at, notes, created_at FROM calendar_entries ORDER BY COALESCE(scheduled_at, created_at) DESC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(CalendarEntry {
        id: r.get(0)?, project_id: r.get(1)?, title: r.get(2)?, platform: r.get(3)?, status: r.get(4)?, scheduled_at: r.get(5)?, notes: r.get(6)?, created_at: r.get(7)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_calendar_entry(id: Option<String>, project_id: Option<String>, title: String, platform: Option<String>, status: String, scheduled_at: Option<String>, notes: Option<String>, db: State<'_, Db>) -> Result<CalendarEntry, String> {
    if title.trim().is_empty() { return Err("Title is required".into()); }
    let conn = db::conn(&db);
    let now = db::now();
    let id = id.unwrap_or_else(db::new_id);
    conn.execute(
        "INSERT INTO calendar_entries(id,project_id,title,platform,status,scheduled_at,notes,created_at,updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)
         ON CONFLICT(id) DO UPDATE SET project_id=excluded.project_id,title=excluded.title,platform=excluded.platform,status=excluded.status,scheduled_at=excluded.scheduled_at,notes=excluded.notes,updated_at=excluded.updated_at",
        rusqlite::params![id, project_id, title.trim(), platform, status, scheduled_at, notes, now],
    ).map_err(|e| e.to_string())?;
    Ok(CalendarEntry { id, project_id, title: title.trim().to_string(), platform, status, scheduled_at, notes, created_at: now })
}

#[tauri::command]
pub fn delete_calendar_entry(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    conn.execute("DELETE FROM calendar_entries WHERE id=?1", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize)]
pub struct DueReminder { pub id: String, pub title: String, pub scheduled_at: String, pub project_id: Option<String> }

#[tauri::command]
pub fn list_due_reminders(db: State<'_, Db>) -> Result<Vec<DueReminder>, String> {
    let conn = db::conn(&db);
    let now = db::now();
    let mut stmt = conn.prepare("SELECT id,title,scheduled_at,project_id FROM calendar_entries WHERE scheduled_at IS NOT NULL AND scheduled_at <= ?1 AND status != 'published' ORDER BY scheduled_at ASC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![now], |r| Ok(DueReminder { id: r.get(0)?, title: r.get(1)?, scheduled_at: r.get(2)?, project_id: r.get(3)? })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
