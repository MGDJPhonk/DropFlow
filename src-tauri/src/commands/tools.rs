use serde::Serialize;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};
use crate::db::{self, Db};
use crate::media::{ffmpeg, net};

pub const FFMPEG_RELEASE_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

#[derive(Serialize, Clone)]
pub struct FfmpegManagerStatus {
    pub current_path: Option<String>,
    pub version: Option<String>,
    pub ffprobe_path: Option<String>,
    pub managed_version: Option<String>,
    pub source_mode: String,
    pub download_url: String,
    pub approx_download_bytes: u64,
    pub free_disk_bytes: u64,
}

fn config_string(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| default.to_string())
}

#[tauri::command]
pub fn get_ffmpeg_manager_status(app: AppHandle, db: State<'_, Db>) -> Result<FfmpegManagerStatus, String> {
    let info = ffmpeg::locate_ffmpeg();
    let data_dir = db::app_data_dir(&app)?;
    let conn = db::conn(&db);
    let source_mode = config_string(&conn, "ffmpeg_source", "auto");
    let mut managed_version: Option<String> = None;
    if let Some(dir) = ffmpeg::managed_bin_dir() {
        if dir.join(ffmpeg_bin_name("ffmpeg")).is_file() {
            managed_version = dir.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
        }
    }
    Ok(FfmpegManagerStatus {
        current_path: info.as_ref().map(|i| i.path.clone()),
        version: info.as_ref().and_then(|i| i.version.clone()),
        ffprobe_path: info.as_ref().and_then(|i| i.ffprobe_path.clone()),
        managed_version,
        source_mode,
        download_url: if cfg!(windows) { FFMPEG_RELEASE_URL.into() } else { "https://ffmpeg.org/download.html".into() },
        approx_download_bytes: 120 * 1024 * 1024,
        free_disk_bytes: net::available_space_bytes(&data_dir).unwrap_or(0),
    })
}

pub fn ffmpeg_bin_name(bin: &str) -> String {
    if cfg!(windows) && !bin.to_lowercase().ends_with(".exe") { format!("{bin}.exe") } else { bin.to_string() }
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("open ffmpeg archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("invalid ffmpeg zip: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("create extract dir: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("read zip entry: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("create dir: {e}"))?;
        } else {
            if let Some(parent) = out.parent() { fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?; }
            let mut target = File::create(&out).map_err(|e| format!("create file: {e}"))?;
            io::copy(&mut entry, &mut target).map_err(|e| format!("extract file: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&out, fs::Permissions::from_mode(0o755));
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn download_managed_ffmpeg(app: AppHandle) -> Result<FfmpegManagerStatus, String> {
    tauri::async_runtime::spawn_blocking(move || download_ffmpeg_blocking(app))
        .await
        .map_err(|e| format!("ffmpeg download task failed: {e}"))?
}

fn download_ffmpeg_blocking(app: AppHandle) -> Result<FfmpegManagerStatus, String> {
    if !cfg!(windows) {
        return Err("Automatic FFmpeg download currently provides Windows builds only. On macOS run 'brew install ffmpeg'; on Linux run 'sudo apt install ffmpeg' (or download from https://ffmpeg.org/download.html). DropFlow will detect it on PATH automatically.".into());
    }
    let data_dir = db::app_data_dir(&app)?;
    let root = data_dir.join("tools").join("ffmpeg");
    let cache = data_dir.join("cache");
    fs::create_dir_all(&root).map_err(|e| format!("create tools dir: {e}"))?;
    fs::create_dir_all(&cache).map_err(|e| format!("create cache dir: {e}"))?;
    let free = net::available_space_bytes(&root)?;
    if free < 400 * 1024 * 1024 {
        return Err(format!("Need at least 400 MB free disk space to install FFmpeg (currently {:.0} MB)", free / 1_048_576));
    }
    let zip_path = cache.join("ffmpeg-essentials.zip");
    let mut last_emit = 0u64;
    net::download_to_file(FFMPEG_RELEASE_URL, &zip_path, |done, total| {
        if done.saturating_sub(last_emit) >= 1024 * 1024 || total.map(|t| done >= t).unwrap_or(false) {
            last_emit = done;
            let _ = app.emit("ffmpeg-download-progress", serde_json::json!({
                "downloaded": done, "total": total
            }));
        }
    })?;
    let release_dir = root.join(format!("release-{}", chrono::Utc::now().format("%Y%m%d-%H%M%S")));
    extract_zip(&zip_path, &release_dir)?;
    let _ = fs::remove_file(&zip_path);
    let bin = ffmpeg::find_managed_bin(&release_dir)
        .ok_or_else(|| "Downloaded FFmpeg archive did not contain a bin directory".to_string())?;
    if !bin.join(ffmpeg_bin_name("ffmpeg")).is_file() || !bin.join(ffmpeg_bin_name("ffprobe")).is_file() {
        return Err("Downloaded FFmpeg archive did not contain ffmpeg and ffprobe binaries".into());
    }
    ffmpeg::configure(&data_dir, "managed");
    if let Some(db_state) = app.try_state::<Db>() {
        let conn = db::conn(&db_state);
        db::set_setting(&conn, "ffmpeg_source", "\"managed\"")?;
    }
    let _ = app.emit("ffmpeg-download-progress", serde_json::json!({"downloaded": 1, "total": 1, "done": true}));
    get_ffmpeg_manager_status(app.clone(), app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?)
}

#[tauri::command]
pub fn set_ffmpeg_source(mode: String, app: AppHandle, db: State<'_, Db>) -> Result<FfmpegManagerStatus, String> {
    if !["auto", "system", "managed"].contains(&mode.as_str()) {
        return Err("FFmpeg source must be auto, system, or managed".into());
    }
    ffmpeg::configure(&db::app_data_dir(&app)?, &mode);
    db::set_setting(&db::conn(&db), "ffmpeg_source", &serde_json::to_string(&mode).map_err(|e| e.to_string())?)?;
    get_ffmpeg_manager_status(app, db)
}
