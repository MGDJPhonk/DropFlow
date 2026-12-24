use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct AudioSource {
    pub id: String,
    pub project_id: String,
    pub role: String,
    pub label: String,
    pub file_path: String,
    pub original_file_path: Option<String>,
    pub is_copy: bool,
    pub duration_ms: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
    pub speed_ratio: Option<f64>,
    pub pitch_preserved: Option<bool>,
    pub source_audio_id: Option<String>,
    pub created_at: String,
}

fn probe_duration_ms(path: &Path) -> Option<i64> {
    crate::media::ffmpeg::probe_duration_ms(path)
}

fn ensure_project_audio_dir(app: &AppHandle, project_id: &str) -> Result<PathBuf, String> {
    let dir = db::app_data_dir(app)?.join("projects").join(project_id).join("audio");
    fs::create_dir_all(&dir).map_err(|e| format!("create audio dir: {e}"))?;
    Ok(dir)
}

#[tauri::command]
pub fn import_audio_file(
    app: AppHandle,
    project_id: String,
    source_path: String,
    copy_into_project: bool,
    db: State<'_, Db>,
) -> Result<AudioSource, String> {
    let src = PathBuf::from(&source_path);
    if !src.exists() { return Err("Selected audio file does not exist".into()); }
    let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("audio").to_lowercase();
    let allowed = ["mp3","wav","flac","m4a","aac","ogg","aiff","wma"];
    if !allowed.contains(&ext.as_str()) {
        return Err(format!("Unsupported audio format: .{ext}"));
    }
    let id = db::new_id();
    let now = db::now();
    let (stored_path, is_copy, original_file_path) = if copy_into_project {
        let dir = ensure_project_audio_dir(&app, &project_id)?;
        let file_name = format!("{}-original.{}", &id[..8], ext);
        let dest = dir.join(file_name);
        fs::copy(&src, &dest).map_err(|e| format!("copy audio: {e}"))?;
        (dest.to_string_lossy().to_string(), true, Some(src.to_string_lossy().to_string()))
    } else {
        (src.to_string_lossy().to_string(), false, Some(src.to_string_lossy().to_string()))
    };

    let duration_ms = probe_duration_ms(Path::new(&stored_path));
    let label = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Original audio").to_string();
    {
        let conn = db::conn(&db);
        let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)", rusqlite::params![project_id], |r| r.get(0)).unwrap_or(false);
        if !exists { return Err("Project not found".into()); }
        conn.execute(
            "INSERT INTO audio_sources(id,project_id,role,label,file_path,original_file_path,is_copy,duration_ms,sample_rate,channels,speed_ratio,pitch_preserved,source_audio_id,created_at,updated_at)
             VALUES (?1,?2,'original',?3,?4,?5,?6,?7,NULL,NULL,NULL,NULL,NULL,?8,?8)",
            rusqlite::params![id, project_id, label, stored_path, original_file_path, if is_copy {1} else {0}, duration_ms, now],
        ).map_err(|e| e.to_string())?;
        conn.execute("UPDATE projects SET updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), project_id]).map_err(|e| e.to_string())?;
    }
    Ok(AudioSource {
        id, project_id, role: "original".into(), label, file_path: stored_path,
        original_file_path, is_copy, duration_ms, sample_rate: None, channels: None,
        speed_ratio: None, pitch_preserved: None, source_audio_id: None, created_at: now,
    })
}

#[tauri::command]
pub fn list_audio_sources(project_id: String, db: State<'_, Db>) -> Result<Vec<AudioSource>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare(
        "SELECT id,project_id,role,label,file_path,original_file_path,is_copy,duration_ms,sample_rate,channels,speed_ratio,pitch_preserved,source_audio_id,created_at
         FROM audio_sources WHERE project_id=?1 ORDER BY CASE role WHEN 'original' THEN 0 ELSE 1 END, created_at ASC"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| {
        Ok(AudioSource {
            id: r.get(0)?, project_id: r.get(1)?, role: r.get(2)?, label: r.get(3)?, file_path: r.get(4)?,
            original_file_path: r.get(5)?, is_copy: r.get::<_,i64>(6)? != 0, duration_ms: r.get(7)?,
            sample_rate: r.get(8)?, channels: r.get(9)?, speed_ratio: r.get(10)?, pitch_preserved: r.get::<_,Option<i64>>(11)?.map(|v| v!=0),
            source_audio_id: r.get(12)?, created_at: r.get(13)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_audio_source(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    conn.execute("DELETE FROM audio_sources WHERE id=?1", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}
