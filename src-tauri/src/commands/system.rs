use serde::Serialize;
use std::process::Command;
use tauri::{AppHandle, State};
use crate::db::{self, Db};

#[derive(Serialize)]
pub struct SystemStatus {
    pub ffmpeg_found: bool,
    pub ffmpeg_version: Option<String>,
    pub ffprobe_found: bool,
    pub data_dir: String,
    pub onboarding_complete: bool,
}

fn tool_version(bin: &str) -> Option<String> {
    let out = Command::new(bin).arg("-version").output().ok()?;
    if !out.status.success() { return None; }
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines().next().map(|l| l.trim().to_string())
}

#[tauri::command]
pub fn get_system_status(app: AppHandle, db: State<'_, Db>) -> Result<SystemStatus, String> {
    let conn = db::conn(&db);
    let onboarding_complete = db::get_setting(&conn, "onboarding_complete")
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let ffmpeg_version = tool_version("ffmpeg");
    let ffprobe_found = tool_version("ffprobe").is_some();
    Ok(SystemStatus {
        ffmpeg_found: ffmpeg_version.is_some(),
        ffmpeg_version,
        ffprobe_found,
        data_dir: db::app_data_dir(&app)?.to_string_lossy().to_string(),
        onboarding_complete,
    })
}

#[tauri::command]
pub fn complete_onboarding(db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    db::set_setting(&conn, "onboarding_complete", "true")
}
