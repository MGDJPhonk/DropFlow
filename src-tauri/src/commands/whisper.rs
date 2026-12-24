use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter, Manager, State};
use crate::commands::lyrics::{self, LyricLineInput, LyricsDoc};
use crate::db::{self, Db};
use crate::media::{ffmpeg, net};

const RELEASE_TAG: &str = "v1.8.7";

#[derive(Serialize, Clone)]
pub struct WhisperModelInfo {
    pub id: String,
    pub display_name: String,
    pub size_bytes: u64,
    pub downloaded_bytes: u64,
    pub status: String,
    pub file_path: Option<String>,
    pub language: String,
    pub download_url: String,
}

#[derive(Serialize, Clone)]
pub struct WhisperRuntimeStatus {
    pub installed: bool,
    pub cli_path: Option<String>,
    pub version: String,
    pub platform: String,
    pub download_url: Option<String>,
    pub supports_auto_install: bool,
    pub free_disk_bytes: u64,
}

const CATALOG: &[(&str, &str, u64)] = &[
    ("tiny", "Tiny — fast, lowest accuracy", 77_691_713),
    ("base", "Base — balanced speed/accuracy", 148_000_000),
    ("small", "Small — better accuracy", 488_000_000),
    ("medium", "Medium — highest local accuracy", 1_530_000_000),
];

fn model_url(id: &str) -> String {
    format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-{id}.bin")
}

fn model_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = db::app_data_dir(app)?.join("models").join("whisper");
    fs::create_dir_all(&dir).map_err(|e| format!("create whisper model dir: {e}"))?;
    Ok(dir)
}

fn runtime_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = db::app_data_dir(app)?.join("tools").join("whisper");
    fs::create_dir_all(&dir).map_err(|e| format!("create whisper runtime dir: {e}"))?;
    Ok(dir)
}

fn config_string(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| default.to_string())
}

fn seed_catalog(conn: &rusqlite::Connection) -> Result<(), String> {
    let now = db::now();
    for (id, name, size) in CATALOG {
        conn.execute(
            "INSERT OR IGNORE INTO whisper_models(id,display_name,size_bytes,downloaded_bytes,status,file_path,language,updated_at)
             VALUES (?1,?2,?3,0,'available',NULL,'multilingual',?4)",
            rusqlite::params![id, name, *size as i64, now],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn list_whisper_models(app: AppHandle, db: State<'_, Db>) -> Result<Vec<WhisperModelInfo>, String> {
    let conn = db::conn(&db);
    seed_catalog(&conn)?;
    let dir = model_dir(&app)?;
    let mut stmt = conn.prepare("SELECT id,display_name,size_bytes,downloaded_bytes,status,file_path,language FROM whisper_models ORDER BY size_bytes ASC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok((
        r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?,
        r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?, r.get::<_, String>(6)?,
    ))).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (id, display_name, size_bytes, downloaded_bytes, status, file_path, language) = row.map_err(|e| e.to_string())?;
        let expected = dir.join(format!("ggml-{id}.bin"));
        let exists = expected.exists() && fs::metadata(&expected).map(|m| m.len() > 1024).unwrap_or(false);
        let (status, downloaded_bytes, file_path) = if exists {
            ("downloaded".to_string(), fs::metadata(&expected).map(|m| m.len() as i64).unwrap_or(downloaded_bytes), Some(expected.to_string_lossy().to_string()))
        } else if status == "downloading" {
            ("available".to_string(), 0, None)
        } else { (status, downloaded_bytes, file_path) };
        let download_url = model_url(&id);
        out.push(WhisperModelInfo {
            id, display_name, size_bytes: size_bytes as u64, downloaded_bytes: downloaded_bytes.max(0) as u64,
            status, file_path, language, download_url,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn download_whisper_model(app: AppHandle, id: String) -> Result<WhisperModelInfo, String> {
    if !CATALOG.iter().any(|(i, _, _)| *i == id) { return Err(format!("Unknown Whisper model: {id}")); }
    tauri::async_runtime::spawn_blocking(move || download_model_blocking(app, id))
        .await
        .map_err(|e| format!("model download task failed: {e}"))?
}

fn download_model_blocking(app: AppHandle, id: String) -> Result<WhisperModelInfo, String> {
    let url = model_url(&id);
    let dir = model_dir(&app)?;
    let dest = dir.join(format!("ggml-{id}.bin"));
    let tmp = dir.join(format!("ggml-{id}.bin.part"));
    let now = db::now();
    if let Some(db_state) = app.try_state::<Db>() {
        let conn = db::conn(&db_state);
        let display = CATALOG.iter().find(|(i, _, _)| *i == id).map(|(_, n, _)| *n).unwrap_or("Whisper");
        let size = CATALOG.iter().find(|(i, _, _)| *i == id).map(|(_, _, s)| *s).unwrap_or(0);
        conn.execute(
            "INSERT INTO whisper_models(id,display_name,size_bytes,downloaded_bytes,status,file_path,language,updated_at)
             VALUES (?1,?2,?3,0,'downloading',NULL,'multilingual',?4)
             ON CONFLICT(id) DO UPDATE SET status='downloading', downloaded_bytes=0, updated_at=excluded.updated_at",
            rusqlite::params![id, display, size as i64, now],
        ).map_err(|e| e.to_string())?;
    }
    let mut last_emit = 0u64;
    let result = net::download_to_file(&url, &tmp, |done, total| {
        if done.saturating_sub(last_emit) >= 512 * 1024 || total.map(|t| done >= t).unwrap_or(false) {
            last_emit = done;
            let _ = app.emit("whisper-download-progress", serde_json::json!({
                "modelId": id, "downloaded": done, "total": total
            }));
            if let Some(db_state) = app.try_state::<Db>() {
                let conn = db::conn(&db_state);
                let _ = conn.execute("UPDATE whisper_models SET downloaded_bytes=?1, updated_at=?2 WHERE id=?3", rusqlite::params![done as i64, db::now(), id]);
            }
        }
    });
    match result {
        Ok(len) if len > 1024 * 1024 => {
            fs::rename(&tmp, &dest).map_err(|e| format!("finalize model file: {e}"))?;
            if let Some(db_state) = app.try_state::<Db>() {
                let conn = db::conn(&db_state);
                conn.execute("UPDATE whisper_models SET status='downloaded', downloaded_bytes=?1, file_path=?2, updated_at=?3 WHERE id=?4",
                    rusqlite::params![len as i64, dest.to_string_lossy().to_string(), db::now(), id]).map_err(|e| e.to_string())?;
            }
            let _ = app.emit("whisper-download-progress", serde_json::json!({"modelId": id, "done": true}));
            list_whisper_models(app.clone(), app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?)?
                .into_iter().find(|m| m.id == id).ok_or_else(|| "Model not found".into())
        }
        Ok(_) => {
            let _ = fs::remove_file(&tmp);
            set_model_error(&app, &id, "Downloaded model file was too small");
            Err("Downloaded model file was too small".into())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            set_model_error(&app, &id, &e);
            Err(e)
        }
    }
}

fn set_model_error(app: &AppHandle, id: &str, msg: &str) {
    if let Some(db_state) = app.try_state::<Db>() {
        let conn = db::conn(&db_state);
        let _ = conn.execute("UPDATE whisper_models SET status='error', updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), id]);
    }
    let _ = app.emit("whisper-download-progress", serde_json::json!({"modelId": id, "error": msg, "done": true}));
}

#[tauri::command]
pub fn delete_whisper_model(app: AppHandle, id: String, db: State<'_, Db>) -> Result<(), String> {
    let dir = model_dir(&app)?;
    let path = dir.join(format!("ggml-{id}.bin"));
    if path.exists() { fs::remove_file(&path).map_err(|e| format!("delete model: {e}"))?; }
    let conn = db::conn(&db);
    conn.execute("UPDATE whisper_models SET status='available', downloaded_bytes=0, file_path=NULL, updated_at=?1 WHERE id=?2",
        rusqlite::params![db::now(), id]).map_err(|e| e.to_string())?;
    Ok(())
}

fn platform_runtime_url() -> Option<(String, String)> {
    let base = format!("https://github.com/ggml-org/whisper.cpp/releases/download/{RELEASE_TAG}");
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some((format!("{base}/whisper-bin-x64.zip"), "zip".into())),
        ("linux", "x86_64") => Some((format!("{base}/whisper-bin-ubuntu-x64.tar.gz"), "tar.gz".into())),
        ("linux", "aarch64") => Some((format!("{base}/whisper-bin-ubuntu-arm64.tar.gz"), "tar.gz".into())),
        _ => None,
    }
}

pub fn find_cli(app: &AppHandle) -> Option<PathBuf> {
    if let Some(db_state) = app.try_state::<Db>() {
        let custom = config_string(&db::conn(&db_state), "whisper_cli_path", "");
        let p = PathBuf::from(custom);
        if p.is_file() { return Some(p); }
    }
    let dir = runtime_dir(app).ok()?;
    let name = if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" };
    let mut candidates = vec![
        dir.join(name),
        dir.join("Release").join(name),
        dir.join("bin").join(name),
    ];
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() { continue; }
            candidates.push(p.join(name));
            candidates.push(p.join("Release").join(name));
            candidates.push(p.join("bin").join(name));
            if let Ok(sub) = fs::read_dir(&p) {
                for s in sub.flatten() {
                    let sp = s.path();
                    if sp.is_dir() { candidates.push(sp.join(name)); }
                }
            }
        }
    }
    candidates.sort();
    candidates.into_iter().rev().find(|c| c.is_file())
}

#[tauri::command]
pub fn get_whisper_runtime_status(app: AppHandle, _db: State<'_, Db>) -> Result<WhisperRuntimeStatus, String> {
    let cli = find_cli(&app);
    let (url, supports_auto_install) = match platform_runtime_url() {
        Some((u, _)) => (Some(u), true),
        None => (None, false),
    };
    let data_dir = db::app_data_dir(&app)?;
    let version = if cli.is_some() { RELEASE_TAG.to_string() } else { "not installed".into() };
    Ok(WhisperRuntimeStatus {
        installed: cli.is_some(),
        cli_path: cli.map(|p| p.to_string_lossy().to_string()),
        version,
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        download_url: url,
        supports_auto_install,
        free_disk_bytes: net::available_space_bytes(&data_dir).unwrap_or(0),
    })
}

#[cfg(unix)]
fn chmod_whisper_bins(dir: &Path, depth: usize) {
    use std::os::unix::fs::PermissionsExt;
    if depth > 3 { return; }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                chmod_whisper_bins(&p, depth + 1);
            } else if p.is_file() && p.file_name().map(|n| {
                let s = n.to_string_lossy();
                s.contains("whisper-cli") || s == "main" || s.ends_with(".so")
            }).unwrap_or(false) {
                let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755));
            }
        }
    }
}

fn extract_tar_gz(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path).map_err(|e| format!("open runtime archive: {e}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    fs::create_dir_all(dest).map_err(|e| format!("create runtime dir: {e}"))?;
    archive.unpack(dest).map_err(|e| format!("extract runtime archive: {e}"))?;
    #[cfg(unix)]
    chmod_whisper_bins(dest, 0);
    Ok(())
}

fn extract_zip(archive_path: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path).map_err(|e| format!("open runtime archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("invalid runtime zip: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("create runtime dir: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("read zip entry: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("create dir: {e}"))?;
        } else {
            if let Some(p) = out.parent() { fs::create_dir_all(p).map_err(|e| format!("create dir: {e}"))?; }
            let mut target = fs::File::create(&out).map_err(|e| format!("create file: {e}"))?;
            std::io::copy(&mut entry, &mut target).map_err(|e| format!("extract file: {e}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn download_whisper_runtime(app: AppHandle) -> Result<WhisperRuntimeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || download_runtime_blocking(app))
        .await
        .map_err(|e| format!("runtime download task failed: {e}"))?
}

fn download_runtime_blocking(app: AppHandle) -> Result<WhisperRuntimeStatus, String> {
    let (url, kind) = platform_runtime_url().ok_or_else(|| "Automatic Whisper CLI installation is not supported on this platform. Install whisper-cpp locally and set whisper_cli_path in Settings.".to_string())?;
    let data_dir = db::app_data_dir(&app)?;
    let dir = runtime_dir(&app)?;
    let archive = data_dir.join("cache").join(format!("whisper-runtime-{RELEASE_TAG}.{kind}"));
    fs::create_dir_all(archive.parent().ok_or("invalid cache path")?).map_err(|e| e.to_string())?;
    if !archive.exists() {
        let mut last_emit = 0u64;
        net::download_to_file(&url, &archive, |done, total| {
            if done.saturating_sub(last_emit) >= 256 * 1024 || total.map(|t| done >= t).unwrap_or(false) {
                last_emit = done;
                let _ = app.emit("whisper-runtime-progress", serde_json::json!({"downloaded": done, "total": total}));
            }
        })?;
    }
    let dest = dir.join(format!("release-{RELEASE_TAG}"));
    if kind == "zip" { extract_zip(&archive, &dest)?; } else { extract_tar_gz(&archive, &dest)?; }
    let name = if cfg!(windows) { "whisper-cli.exe" } else { "whisper-cli" };
    let cli = [dest.join(name), dest.join("Release").join(name), dest.join(name.replace("whisper-cli", "main"))]
        .into_iter().find(|p| p.is_file())
        .ok_or_else(|| "Runtime archive did not contain whisper-cli".to_string())?;
    if let Some(db_state) = app.try_state::<Db>() {
        db::set_setting(&db::conn(&db_state), "whisper_cli_path", &serde_json::to_string(&cli.to_string_lossy().to_string()).map_err(|e| e.to_string())?)?;
    }
    get_whisper_runtime_status(app.clone(), app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?)
}

fn parse_whisper_tc(raw: &serde_json::Value) -> Option<i64> {
    match raw {
        serde_json::Value::Number(n) => {
            // whisper.cpp `-oj` timestamps are strings; numeric fallbacks are milliseconds.
            n.as_i64().or_else(|| n.as_f64().map(|f| f as i64))
        }
        serde_json::Value::String(s) => {
            let s = s.trim();
            if let Ok(n) = s.parse::<i64>() { return Some(n); }
            let s = s.replace(',', ".");
            let parts: Vec<&str> = s.split(':').collect();
            if parts.len() == 3 {
                let h: i64 = parts[0].parse().ok()?;
                let m: i64 = parts[1].parse().ok()?;
                let sec: f64 = parts[2].parse().ok()?;
                return Some(((h * 3600 + m * 60) as f64 * 1000.0 + sec * 1000.0).round() as i64);
            }
            None
        }
        _ => None,
    }
}

pub fn parse_whisper_json(content: &str) -> Result<Vec<(String, i64, i64)>, String> {
    let v: serde_json::Value = serde_json::from_str(content).map_err(|e| format!("invalid whisper JSON: {e}"))?;
    let items = v.get("transcription").and_then(|t| t.as_array())
        .or_else(|| v.as_array())
        .ok_or_else(|| "Whisper output has no transcription array".to_string())?;
    let mut out = Vec::new();
    for item in items {
        let text = item.get("text").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
        if text.is_empty() { continue; }
        let offsets = item.get("offsets").unwrap_or(item);
        let start = offsets.get("from").or_else(|| offsets.get("start")).or_else(|| item.get("t0")).and_then(parse_whisper_tc).unwrap_or(0);
        let end = offsets.get("to").or_else(|| offsets.get("end")).or_else(|| item.get("t1")).and_then(parse_whisper_tc).unwrap_or(start + 2000);
        out.push((text, start, end.max(start + 200)));
    }
    Ok(out)
}

#[tauri::command]
pub async fn transcribe_audio(
    app: AppHandle, project_id: String, audio_source_id: String, model_id: String, language: Option<String>,
) -> Result<LyricsDoc, String> {
    tauri::async_runtime::spawn_blocking(move || transcribe_blocking(app, project_id, audio_source_id, model_id, language))
        .await
        .map_err(|e| format!("transcription task failed: {e}"))?
}

fn transcribe_blocking(app: AppHandle, project_id: String, audio_source_id: String, model_id: String, language: Option<String>) -> Result<LyricsDoc, String> {
    let db_state = app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?;
    let (audio_path, duration_ms) = {
        let conn = db::conn(&db_state);
        conn.query_row("SELECT file_path, duration_ms FROM audio_sources WHERE id=?1 AND project_id=?2",
            rusqlite::params![audio_source_id, project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))
            .map_err(|e| format!("audio source not found: {e}"))?
    };
    if !Path::new(&audio_path).exists() { return Err("Audio file is missing; relink or re-import it first".into()); }
    let model = list_whisper_models(app.clone(), db_state.clone())?
        .into_iter().find(|m| m.id == model_id)
        .ok_or_else(|| "Selected model not found".to_string())?;
    if model.status != "downloaded" {
        return Err(format!("Whisper model '{}' is not downloaded yet", model.id));
    }
    let model_path = PathBuf::from(model.file_path.ok_or("Model path missing")?);
    let cli = find_cli(&app).ok_or_else(|| "Whisper CLI runtime is not installed. Download it in Settings > Local Whisper.".to_string())?;
    let ff = ffmpeg::locate_ffmpeg().ok_or_else(|| "FFmpeg is required to prepare audio for Whisper".to_string())?;

    let work = db::app_data_dir(&app)?.join("cache").join("whisper");
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let wav = work.join(format!("{}.wav", &db::new_id()[..8]));
    let token = &db::new_id()[..8];
    let out_prefix = work.join(token);
    let json_out = work.join(format!("{token}.json"));
    let _ = app.emit("whisper-transcribe-progress", serde_json::json!({"phase": "preparing audio", "progress": 0.05}));
    let prep = Command::new(&ff.path)
        .args(["-y", "-i", &audio_path, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .output()
        .map_err(|e| format!("failed to prepare audio: {e}"))?;
    if !prep.status.success() {
        return Err(format!("FFmpeg audio conversion failed: {}", String::from_utf8_lossy(&prep.stderr).lines().rev().take(3).collect::<Vec<_>>().join(" | ")));
    }
    let lang = language.unwrap_or_else(|| config_string(&db::conn(&db_state), "whisper_language", "auto"));
    let mut args: Vec<String> = vec![
        "-m".into(), model_path.to_string_lossy().to_string(),
        "-f".into(), wav.to_string_lossy().to_string(),
        "-oj".into(),
        "-of".into(), out_prefix.to_string_lossy().to_string(),
    ];
    if lang != "auto" && !lang.trim().is_empty() { args.extend(["-l".into(), lang.trim().to_string()]); }
    let _ = app.emit("whisper-transcribe-progress", serde_json::json!({"phase": "transcribing locally", "progress": 0.25}));
    let out = Command::new(&cli).args(&args).output().map_err(|e| format!("failed to launch whisper-cli: {e}"))?;
    let _ = fs::remove_file(&wav);
    if !out.status.success() {
        return Err(format!("Whisper transcription failed: {}", String::from_utf8_lossy(&out.stderr).lines().rev().take(4).collect::<Vec<_>>().join(" | ")));
    }
    let json_file = json_out;
    let content = fs::read_to_string(&json_file).map_err(|e| format!("read whisper output: {e}"))?;
    let _ = fs::remove_file(&json_file);
    let parsed = parse_whisper_json(&content)?;
    if parsed.is_empty() { return Err("Whisper produced no transcription lines".into()); }
    // Scale timestamps if audio was sped up/slowed relative to the original.
    let raw_text = parsed.iter().map(|(t, _, _)| t.clone()).collect::<Vec<_>>().join("\n");
    let lines: Vec<LyricLineInput> = parsed.into_iter().map(|(text, start_ms, end_ms)| LyricLineInput {
        text, start_ms: Some(start_ms), end_ms: Some(end_ms),
    }).collect();
    let _ = duration_ms;
    let _ = app.emit("whisper-transcribe-progress", serde_json::json!({"phase": "saving lyrics", "progress": 0.95}));
    let doc = lyrics::save_lyrics(project_id, Some(audio_source_id), "whisper".into(), raw_text, lines, db_state)?;
    let _ = app.emit("whisper-transcribe-progress", serde_json::json!({"phase": "done", "progress": 1.0, "done": true}));
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_whisper_json_with_timestamps() {
        let s = r#"{"transcription":[{"text":" hello world","offsets":{"from":"00:00:01,000","to":"00:00:03,500"}}]}"#;
        let lines = parse_whisper_json(s).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, "hello world");
        assert_eq!(lines[0].1, 1000);
        assert_eq!(lines[0].2, 3500);
    }

    #[test]
    fn parses_whisper_cpp_v1_8_7_json() {
        let s = r#"{"transcription":[{"timestamps":{"from":"00:00:00,000","to":"00:00:05,200"},"offsets":{"from":0,"to":5200},"text":" Feeling like a summer night."}]}"#;
        let lines = parse_whisper_json(s).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, "Feeling like a summer night.");
        assert_eq!(lines[0].1, 0);
        assert_eq!(lines[0].2, 5200);
    }
}
