use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};
use crate::media::ffmpeg::{self, AudioVariantSpec};
use std::path::PathBuf;

#[derive(Serialize)]
pub struct CreatedVariant {
    pub id: String,
    pub label: String,
    pub file_path: String,
    pub duration_ms: Option<i64>,
    pub speed_ratio: f64,
    pub pitch_preserved: bool,
}

#[tauri::command]
pub fn create_audio_variant(
    project_id: String,
    source_audio_id: String,
    label: String,
    speed_ratio: f64,
    preserve_pitch: bool,
    db: State<'_, Db>,
) -> Result<CreatedVariant, String> {
    if !(0.25..=1.5).contains(&speed_ratio) { return Err("Speed ratio must be between 0.25 and 1.5".into()); }
    let ff = ffmpeg::locate_ffmpeg().ok_or("FFmpeg not found. Install FFmpeg or configure a managed binary in Settings.")?;
    let (src_path, src_ext) = {
        let conn = db::conn(&db);
        let row: (String, String) = conn.query_row(
            "SELECT file_path, label FROM audio_sources WHERE id=?1 AND project_id=?2",
            rusqlite::params![source_audio_id, project_id],
            |r| Ok((r.get(0)?, r.get(1)?))
        ).map_err(|_| "Source audio not found".to_string())?;
        let ext = std::path::Path::new(&row.0).extension().and_then(|s| s.to_str()).unwrap_or("mp3").to_lowercase();
        (row.0, ext)
    };
    let input = PathBuf::from(&src_path);
    if !input.exists() { return Err(format!("Source audio file is missing: {}", src_path)); }

    let out_dir = input.parent().ok_or("Invalid source path")?.to_path_buf();
    let id = db::new_id();
    let safe_label: String = label.chars().map(|c| if c.is_alphanumeric() || c=='-' || c=='_' { c } else { '_' }).collect();
    let out_name = format!("{}-{}.{ext}", &id[..8], if safe_label.is_empty() { "variant".to_string() } else { safe_label.to_lowercase() }, ext = src_ext);
    let output = out_dir.join(out_name);

    let spec = AudioVariantSpec { input: input.clone(), output: output.clone(), speed_ratio, preserve_pitch };
    let args = ffmpeg::build_audio_variant_args(&spec)?;
    ffmpeg::run_ffmpeg(std::path::Path::new(&ff.path), &args)?;

    let duration_ms = ffmpeg::probe_duration_ms(&output).or_else(|| ffmpeg::probe_duration_ms(&input).map(|d| (d as f64 / speed_ratio).round() as i64));
    let now = db::now();
    let stored = output.to_string_lossy().to_string();
    {
        let conn = db::conn(&db);
        conn.execute(
            "INSERT INTO audio_sources(id,project_id,role,label,file_path,original_file_path,is_copy,duration_ms,sample_rate,channels,speed_ratio,pitch_preserved,source_audio_id,created_at,updated_at)
             VALUES (?1,?2,'variant',?3,?4,NULL,1,?5,NULL,NULL,?6,?7,?8,?9,?9)",
            rusqlite::params![id, project_id, label, stored, duration_ms, speed_ratio, if preserve_pitch {1} else {0}, source_audio_id, now],
        ).map_err(|e| e.to_string())?;
        conn.execute("UPDATE projects SET updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), project_id]).map_err(|e| e.to_string())?;
    }
    Ok(CreatedVariant { id, label, file_path: stored, duration_ms, speed_ratio, pitch_preserved: preserve_pitch })
}

#[tauri::command]
pub fn locate_media_tools() -> Result<serde_json::Value, String> {
    let ff = ffmpeg::locate_ffmpeg();
    Ok(serde_json::json!({
        "ffmpeg": ff.as_ref().map(|f| serde_json::json!({"path": f.path, "version": f.version})),
        "ffprobe": ff.as_ref().and_then(|f| f.ffprobe_path.clone()),
    }))
}
