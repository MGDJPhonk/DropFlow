use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_notification::NotificationExt;
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct ScheduledNotification {
    pub id: String,
    pub calendar_entry_id: Option<String>,
    pub fire_at: String,
    pub fired_at: Option<String>,
    pub status: String,
    pub message: String,
}

fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

fn enabled(conn: &rusqlite::Connection) -> bool {
    db::get_setting(conn, "notifications_enabled")
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

fn default_offset(conn: &rusqlite::Connection) -> i64 {
    db::get_setting(conn, "reminder_minutes_default")
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_i64())
        .unwrap_or(30)
}

/// Rebuilds pending OS reminder rows from calendar entries whose status is still pending.
#[tauri::command]
pub fn sync_reminder_notifications(db: State<'_, Db>) -> Result<Vec<ScheduledNotification>, String> {
    let conn = db::conn(&db);
    if !enabled(&conn) {
        conn.execute("DELETE FROM notifications WHERE status='pending'", []).map_err(|e| e.to_string())?;
        return Ok(Vec::new());
    }
    let offset_default = default_offset(&conn);
    let mut stmt = conn.prepare("SELECT id, title, platform, scheduled_at, reminder_enabled, reminder_offset_minutes FROM calendar_entries WHERE status != 'published'")
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok((
        r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?,
        r.get::<_, i64>(4)? != 0, r.get::<_, i64>(5)?,
    ))).map_err(|e| e.to_string())?;
    let mut pending = Vec::new();
    for row in rows {
        let (id, title, platform, scheduled_at, rem_on, rem_offset) = row.map_err(|e| e.to_string())?;
        let Some(at) = parse_time(&scheduled_at) else { continue };
        conn.execute("DELETE FROM notifications WHERE calendar_entry_id=?1 AND status='pending'", rusqlite::params![id]).map_err(|e| e.to_string())?;
        if !rem_on { continue; }
        let offset = if rem_offset > 0 { rem_offset } else { offset_default };
        let fire_at = (at - Duration::minutes(offset)).to_rfc3339();
        let message = format!("Upcoming {platform} post: {title}");
        let notif_id = db::new_id();
        conn.execute(
            "INSERT INTO notifications(id,calendar_entry_id,fire_at,fired_at,status,message,created_at) VALUES (?1,?2,?3,NULL,'pending',?4,?5)",
            rusqlite::params![notif_id, id, fire_at, message, db::now()],
        ).map_err(|e| e.to_string())?;
        pending.push(ScheduledNotification { id: notif_id, calendar_entry_id: Some(id), fire_at, fired_at: None, status: "pending".into(), message });
    }
    Ok(pending)
}

#[tauri::command]
pub fn list_scheduled_notifications(db: State<'_, Db>) -> Result<Vec<ScheduledNotification>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT id, calendar_entry_id, fire_at, fired_at, status, message FROM notifications ORDER BY fire_at DESC LIMIT 100").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(ScheduledNotification {
        id: r.get(0)?, calendar_entry_id: r.get(1)?, fire_at: r.get(2)?,
        fired_at: r.get(3)?, status: r.get(4)?, message: r.get(5)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Delivers due reminders as native OS notifications, and marks them fired.
#[tauri::command]
pub fn fire_due_notifications(app: AppHandle, db: State<'_, Db>) -> Result<Vec<String>, String> {
    let conn = db::conn(&db);
    if !enabled(&conn) { return Ok(Vec::new()); }
    let now = db::now();
    let mut stmt = conn.prepare("SELECT id, message FROM notifications WHERE status='pending' AND fire_at <= ?1 ORDER BY fire_at ASC LIMIT 20")
        .map_err(|e| e.to_string())?;
    let due: Vec<(String, String)> = stmt.query_map(rusqlite::params![now], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let mut sent = Vec::new();
    for (id, message) in due {
        let result = app.notification().builder()
            .title("DropFlow Publishing Reminder")
            .body(message.clone())
            .show();
        let fired = result.is_ok();
        let status = if fired { "fired" } else { "failed" };
        let _ = conn.execute("UPDATE notifications SET status=?1, fired_at=?2 WHERE id=?3",
            rusqlite::params![status, db::now(), id]);
        if fired { sent.push(message); }
    }
    Ok(sent)
}
