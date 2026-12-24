use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};
use crate::db::{self, Db};

#[derive(Serialize)]
pub struct Settings {
    pub theme: String,
    pub default_project_dir: Option<String>,
    pub default_resolution: String,
    pub default_fps: i64,
    pub hw_accel: String,
    pub render_quality: String,
    pub max_parallel_jobs: i64,
    pub pixabay_api_key_set: bool,
    pub language: String,
    pub onboarding_complete: bool,
    pub notifications_enabled: bool,
    pub reminder_minutes_default: i64,
    pub auto_update_check: bool,
    pub update_repo: String,
    pub ffmpeg_source: String,
    pub whisper_language: String,
    pub whisper_model: String,
}

fn get_string(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| default.to_string())
}
fn get_bool(conn: &rusqlite::Connection, key: &str, default: bool) -> bool {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}
fn get_i64(conn: &rusqlite::Connection, key: &str, default: i64) -> i64 {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<Value>(&v).ok())
        .and_then(|v| v.as_i64())
        .unwrap_or(default)
}
fn get_opt_string(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    db::get_setting(conn, key).and_then(|v| {
        let parsed: Value = serde_json::from_str(&v).ok()?;
        match parsed {
            Value::String(s) if !s.is_empty() => Some(s),
            _ => None,
        }
    })
}

#[tauri::command]
pub fn get_settings(db: State<'_, Db>) -> Result<Settings, String> {
    let conn = db::conn(&db);
    Ok(Settings {
        theme: get_string(&conn, "theme", "light"),
        default_project_dir: get_opt_string(&conn, "default_project_dir"),
        default_resolution: get_string(&conn, "default_resolution", "1080p"),
        default_fps: get_i64(&conn, "default_fps", 30),
        hw_accel: get_string(&conn, "hw_accel", "auto"),
        render_quality: get_string(&conn, "render_quality", "high"),
        max_parallel_jobs: get_i64(&conn, "max_parallel_jobs", 2),
        pixabay_api_key_set: get_bool(&conn, "pixabay_api_key_set", false),
        language: get_string(&conn, "language", "en"),
        onboarding_complete: get_bool(&conn, "onboarding_complete", false),
        notifications_enabled: get_bool(&conn, "notifications_enabled", true),
        reminder_minutes_default: get_i64(&conn, "reminder_minutes_default", 30),
        auto_update_check: get_bool(&conn, "auto_update_check", true),
        update_repo: get_string(&conn, "update_repo", "dropflow-app/dropflow"),
        ffmpeg_source: get_string(&conn, "ffmpeg_source", "auto"),
        whisper_language: get_string(&conn, "whisper_language", "auto"),
        whisper_model: get_string(&conn, "whisper_model", "tiny"),
    })
}

#[tauri::command]
pub fn get_settings_raw(db: State<'_, Db>) -> Result<serde_json::Map<String, Value>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT key, value FROM settings ORDER BY key").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
    let mut map = serde_json::Map::new();
    for row in rows {
        let (k, v) = row.map_err(|e| e.to_string())?;
        map.insert(k, serde_json::from_str(&v).unwrap_or(Value::String(v.clone())));
    }
    Ok(map)
}

#[tauri::command]
pub fn set_setting(key: String, value: String, db: State<'_, Db>) -> Result<(), String> {
    let allowed = [
        "theme","default_project_dir","default_resolution","default_fps","hw_accel","render_quality",
        "max_parallel_jobs","onboarding_complete","pixabay_api_key","pixabay_api_key_set","language",
        "temp_dir","model_dir","footage_library_dir","notifications_enabled","reminder_minutes_default",
        "export_dir","auto_update_check","update_repo","subtitle_style","ffmpeg_source","queue_paused",
        "hwaccel_fallback","whisper_language","whisper_model","whisper_cli_path"
    ];
    if key == "pixabay_api_key" {
        let v: String = serde_json::from_str(&value).unwrap_or_else(|_| value.clone());
        let conn = db::conn(&db);
        db::set_setting(&conn, "pixabay_api_key", &serde_json::to_string(&v).map_err(|e| e.to_string())?)?;
        let flag = if v.trim().is_empty() { "false" } else { "true" };
        return db::set_setting(&conn, "pixabay_api_key_set", flag);
    }
    if !allowed.contains(&key.as_str()) {
        return Err(format!("Unknown setting: {key}"));
    }
    // value is expected to be a JSON literal (string/number/bool/null)
    let parsed: Value = serde_json::from_str(&value).unwrap_or(Value::String(value.clone()));
    let normalized = serde_json::to_string(&parsed).map_err(|e| e.to_string())?;
    let conn = db::conn(&db);
    db::set_setting(&conn, &key, &normalized)
}

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub os: String,
    pub arch: String,
}

#[tauri::command]
pub fn get_app_info(app: AppHandle) -> Result<AppInfo, String> {
    let data_dir = db::app_data_dir(&app)?.to_string_lossy().to_string();
    Ok(AppInfo {
        version: app.config().version.clone().unwrap_or_else(|| "0.1.0".into()),
        data_dir,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
    })
}
