pub mod migrations;

use rusqlite::{params, Connection};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub struct Db(pub Mutex<Connection>);

pub fn init(app: &AppHandle) -> Result<(), String> {
    let dir = app_data_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| format!("create data dir: {e}"))?;
    fs::create_dir_all(dir.join("projects")).map_err(|e| format!("create projects dir: {e}"))?;
    fs::create_dir_all(dir.join("models")).map_err(|e| format!("create models dir: {e}"))?;
    fs::create_dir_all(dir.join("cache")).map_err(|e| format!("create cache dir: {e}"))?;
    let db_path = dir.join("dropflow.db");
    let conn = Connection::open(&db_path).map_err(|e| format!("open db {}: {e}", db_path.display()))?;
    conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
    conn.pragma_update(None, "foreign_keys", "ON").map_err(|e| e.to_string())?;
    conn.pragma_update(None, "synchronous", "NORMAL").map_err(|e| e.to_string())?;
    migrations::run(&conn)?;
    app.manage(Db(Mutex::new(conn)));
    Ok(())
}

pub fn app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| format!("app data dir: {e}"))
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn conn<'a>(db: &'a tauri::State<'_, Db>) -> std::sync::MutexGuard<'a, Connection> {
    db.0.lock().expect("db mutex poisoned")
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).ok()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
        params![key, value, now()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn ensure_default_settings(conn: &Connection) -> Result<(), String> {
    let defaults: &[(&str, &str)] = &[
        ("theme", "\"light\""),
        ("default_project_dir", "null"),
        ("default_resolution", "\"1080p\""),
        ("default_fps", "30"),
        ("hw_accel", "\"auto\""),
        ("render_quality", "\"high\""),
        ("max_parallel_jobs", "2"),
        ("onboarding_complete", "false"),
        ("pixabay_api_key_set", "false"),
        ("language", "\"en\""),
        ("subtitle_style", "null"),
        ("ffmpeg_source", "\"auto\""),
        ("queue_paused", "false"),
        ("hwaccel_fallback", "true"),
        ("notifications_enabled", "true"),
        ("reminder_minutes_default", "30"),
        ("auto_update_check", "true"),
        ("update_repo", "\"dropflow-app/dropflow\""),
        ("whisper_language", "\"auto\""),
        ("whisper_model", "\"tiny\""),
    ];
    for (k, v) in defaults {
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key=?1)", params![k], |r| r.get(0)).unwrap_or(false);
        if !exists { set_setting(conn, k, v)?; }
    }
    Ok(())
}
