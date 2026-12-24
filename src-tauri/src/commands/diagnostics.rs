use serde::Serialize;
use tauri::{AppHandle, State};
use crate::db::{self, Db};
use crate::media::ffmpeg;

#[derive(Serialize)]
pub struct Diagnostics {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
    pub ffmpeg: Option<String>,
    pub ffprobe: Option<String>,
    pub projects: i64,
    pub videos: i64,
    pub render_jobs: i64,
}

#[tauri::command]
pub fn export_diagnostics(app: AppHandle, db: State<'_, Db>) -> Result<String, String> {
    let conn = db::conn(&db);
    let data_dir = db::app_data_dir(&app)?;
    let projects: i64 = conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0)).unwrap_or(0);
    let videos: i64 = conn.query_row("SELECT COUNT(*) FROM generated_videos", [], |r| r.get(0)).unwrap_or(0);
    let render_jobs: i64 = conn.query_row("SELECT COUNT(*) FROM render_jobs", [], |r| r.get(0)).unwrap_or(0);
    let ff = ffmpeg::locate_ffmpeg();
    let diag = Diagnostics {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        data_dir: data_dir.to_string_lossy().to_string(),
        ffmpeg: ff.as_ref().and_then(|f| f.version.clone()).or_else(|| ff.as_ref().map(|f| f.path.clone())),
        ffprobe: ff.as_ref().and_then(|f| f.ffprobe_path.clone()),
        projects, videos, render_jobs,
    };
    let out = data_dir.join("diagnostics.json");
    std::fs::write(&out, serde_json::to_string_pretty(&diag).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().to_string())
}

#[tauri::command]
pub fn detect_hwaccel() -> Result<serde_json::Value, String> {
    let ff = ffmpeg::locate_ffmpeg().ok_or("FFmpeg not found")?;
    let out = std::process::Command::new(&ff.path).args(["-hide_banner","-encoders"]).output().map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let has = |name: &str| s.contains(name);
    Ok(serde_json::json!({
        "h264_nvenc": has("h264_nvenc"),
        "h264_qsv": has("h264_qsv"),
        "h264_amf": has("h264_amf"),
        "h264_videotoolbox": has("h264_videotoolbox"),
        "cpu_libx264": has("libx264"),
    }))
}
