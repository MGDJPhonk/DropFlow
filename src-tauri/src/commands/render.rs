use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use crate::db::{self, Db};
use crate::media::{ffmpeg, subtitles};
use crate::render::{queue, timeline::TimelineSegment};

#[derive(Serialize, Deserialize, Clone)]
pub struct RenderJob {
    pub id: String,
    pub project_id: String,
    pub video_id: Option<String>,
    pub status: String,
    pub progress: f64,
    pub phase: Option<String>,
    pub error_message: Option<String>,
    pub output_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct TimedLyricLine {
    pub text: String,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct RenderRequest {
    pub project_id: String,
    pub audio_path: String,
    #[serde(default)]
    pub footage_path: Option<String>,
    #[serde(default)]
    pub srt_path: Option<String>,
    pub output_name: String,
    #[serde(default)]
    pub start_ms: i64,
    pub duration_ms: i64,
    #[serde(default = "default_width")]
    pub width: i64,
    #[serde(default = "default_height")]
    pub height: i64,
    #[serde(default = "default_fps")]
    pub fps: i64,
    #[serde(default)]
    pub with_subtitles: bool,
    #[serde(default)]
    pub lyrics_text: Option<String>,
    #[serde(default)]
    pub lyric_lines: Option<Vec<TimedLyricLine>>,
    #[serde(default)]
    pub subtitle_style_json: Option<String>,
    #[serde(default)]
    pub timeline_segments: Option<Vec<TimelineSegment>>,
    #[serde(default)]
    pub encoder: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
}

fn default_width() -> i64 { 1080 }
fn default_height() -> i64 { 1920 }
fn default_fps() -> i64 { 30 }

pub fn emit_progress(app: &AppHandle, job_id: &str, progress: f64, phase: &str) {
    let _ = app.emit("render-progress", serde_json::json!({"jobId": job_id, "progress": progress, "phase": phase}));
}

fn ensure_dir(p: &Path) -> Result<(), String> {
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    Ok(())
}

/// Returns video codec args + preset/CRF for the requested encoder and quality tier.
pub fn encoder_settings(encoder: &str, quality: &str) -> (Vec<String>, String, String) {
    let (preset, crf) = match quality {
        "draft" => ("ultrafast", "28"),
        "standard" => ("veryfast", "23"),
        "max" => ("slow", "16"),
        _ => ("medium", "20"),
    };
    let args: Vec<String> = match encoder {
        "nvenc" => vec!["-c:v".into(), "h264_nvenc".into(), "-preset".into(), "p4".into(), "-cq".into(), crf.into()],
        "qsv" => vec!["-c:v".into(), "h264_qsv".into(), "-preset".into(), "medium".into(), "-global_quality".into(), crf.into()],
        "amf" => vec!["-c:v".into(), "h264_amf".into(), "-quality".into(), "balanced".into(), "-rc".into(), "cqp".into(), "-qp_i".into(), crf.into(), "-qp_p".into(), crf.into()],
        "videotoolbox" => vec!["-c:v".into(), "h264_videotoolbox".into(), "-q:v".into(), crf.into()],
        _ => vec!["-c:v".into(), "libx264".into(), "-preset".into(), preset.into(), "-crf".into(), crf.into()],
    };
    (args, preset.to_string(), crf.to_string())
}

#[cfg(test)]
pub fn build_render_args(req: &RenderRequest, output: &Path, actual_srt: Option<&Path>) -> Vec<String> {
    build_render_args_with(req, output, actual_srt, "cpu", "high")
}

pub fn build_render_args_with(req: &RenderRequest, output: &Path, actual_srt: Option<&Path>, encoder: &str, quality: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["-y".into()];
    let ss = format!("{:.3}", (req.start_ms.max(0) as f64) / 1000.0);
    let dur = format!("{:.3}", (req.duration_ms.max(500) as f64) / 1000.0);
    let has_footage = req.footage_path.as_ref().map(|p| Path::new(p).exists()).unwrap_or(false);

    if has_footage {
        args.extend(["-stream_loop".into(), "-1".into(), "-i".into(), req.footage_path.clone().unwrap()]);
    } else {
        args.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("color=c=black:s={}x{}:r={}", req.width, req.height, req.fps)]);
    }
    args.extend(["-ss".into(), ss, "-t".into(), dur.clone(), "-i".into(), req.audio_path.clone()]);

    let vf_base = format!("scale={}x{}:force_original_aspect_ratio=increase,crop={}:{},fps={},format=yuv420p", req.width, req.height, req.width, req.height, req.fps);
    let vf = if req.with_subtitles {
        let sub = actual_srt.map(Path::to_path_buf).or_else(|| req.srt_path.as_ref().map(PathBuf::from));
        if let Some(srt) = sub {
            if srt.exists() {
                let style = subtitles::SubtitleStyle::from_setting(req.subtitle_style_json.as_deref());
                format!("{vf_base},{}", subtitles::SubtitleStyle::filter_for(&srt, &style))
            } else { vf_base }
        } else { vf_base }
    } else { vf_base };

    args.extend(["-vf".into(), vf]);
    args.extend(["-map".into(), "0:v:0".into(), "-map".into(), "1:a:0".into()]);
    let (video_args, _, _) = encoder_settings(encoder, quality);
    args.extend(video_args);
    args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
    args.extend(["-shortest".into(), "-movflags".into(), "+faststart".into()]);
    args.push(output.to_string_lossy().to_string());
    args
}

#[cfg(test)]
pub fn write_simple_srt(lyrics_text: &str, duration_ms: i64, out: &Path) -> Result<(), String> {
    let lines: Vec<String> = lyrics_text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() { return Err("No lyric lines to render as subtitles".into()); }
    write_timed_srt(&lines.iter().map(|l| (l.clone(), 0, 0)).collect::<Vec<_>>(), duration_ms, out)
}

/// Writes a real SRT file; entries with start_ms == 0 are distributed evenly.
#[cfg(test)]
pub fn write_timed_srt(lines: &[(String, i64, i64)], duration_ms: i64, out: &Path) -> Result<(), String> {
    if lines.is_empty() { return Err("No lyric lines to render as subtitles".into()); }
    let total = duration_ms.max(1000);
    let timed: Vec<(String, i64, i64)> = lines.iter().enumerate().map(|(i, (text, s, e))| {
        let start = if *s > 0 { *s } else { (i as f64 * total as f64 / lines.len() as f64) as i64 };
        let end = if *e > start { *e.min(&total) } else { (((i + 1) as f64 * total as f64 / lines.len() as f64) as i64).min(total) };
        (text.clone(), start, end.max(start + 200))
    }).collect();
    let s: String = timed.iter().enumerate().map(|(i, (text, st, en))| {
        format!("{}\n{} --> {}\n{}\n\n", i + 1, fmt_tc(*st), fmt_tc(*en), text)
    }).collect();
    std::fs::write(out, s).map_err(|e| format!("write srt: {e}"))
}

#[cfg(test)]
fn fmt_tc(ms: i64) -> String {
    let ms = ms.max(0);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let mil = ms % 1000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, mil)
}

pub fn create_job_row(conn: &rusqlite::Connection, req: &RenderRequest, output: &Path, subtitle_path: Option<&Path>) -> Result<(String, String), String> {
    let id = db::new_id();
    let now = db::now();
    let config_json = serde_json::to_string(req).map_err(|e| e.to_string())?;
    let out_str = output.to_string_lossy().to_string();
    conn.execute(
        "INSERT INTO render_jobs(id,project_id,video_id,status,progress,phase,logs,error_message,started_at,finished_at,created_at,updated_at,config_json,output_path,batch_id,attempts)
         VALUES (?1,?2,NULL,'queued',0,'queued',NULL,NULL,NULL,NULL,?3,?3,?4,?5,NULL,0)",
        rusqlite::params![id, req.project_id, now, config_json, out_str],
    ).map_err(|e| e.to_string())?;
    let video_id = db::new_id();
    conn.execute(
        "INSERT INTO generated_videos(id,project_id,name,status,output_path,config_json,duration_ms,width,height,fps,file_size_bytes,error_message,created_at,updated_at)
         VALUES (?1,?2,?3,'queued',?4,?5,?6,?7,?8,?9,NULL,NULL,?10,?10)",
        rusqlite::params![video_id, req.project_id, req.output_name, out_str, config_json, req.duration_ms, req.width, req.height, req.fps, now],
    ).map_err(|e| e.to_string())?;
    conn.execute("UPDATE render_jobs SET video_id=?1 WHERE id=?2", rusqlite::params![video_id, id]).map_err(|e| e.to_string())?;
    if let Some(sp) = subtitle_path {
        let _ = sp;
    }
    Ok((id, video_id))
}

pub fn prepare_request(app: &AppHandle, req: &RenderRequest) -> Result<(RenderRequest, PathBuf, Option<PathBuf>), String> {
    let out_dir = db::app_data_dir(app)?.join("projects").join(&req.project_id).join("exports");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("create exports dir: {e}"))?;
    let safe_name: String = req.output_name.chars().map(|c| if c.is_alphanumeric() || c=='-'||c=='_'||c==' ' { c } else { '_' }).collect();
    let base = safe_name.trim().replace(' ', "_");
    let stamp = &db::new_id()[..8];
    let output = out_dir.join(format!("{}-{}.mp4", base, stamp));
    ensure_dir(&output)?;

    let mut req2 = req.clone();
    let mut subtitle_file: Option<PathBuf> = None;
    if req2.with_subtitles {
        let style = subtitles::SubtitleStyle::from_setting(req2.subtitle_style_json.as_deref());
        let timed: Vec<(String, i64, i64)> = if let Some(lines) = &req2.lyric_lines {
            lines.iter().map(|l| (l.text.clone(), l.start_ms, l.end_ms)).filter(|l| !l.0.trim().is_empty()).collect()
        } else if let Some(text) = &req2.lyrics_text {
            text.lines().map(|l| (l.trim().to_string(), 0, 0)).filter(|l| !l.0.is_empty()).collect()
        } else { Vec::new() };
        if !timed.is_empty() {
            let ass_path = out_dir.join(format!("{}-{}.ass", base, stamp));
            let ass = subtitles::build_ass_for_size(&timed, &style, req2.width, req2.height);
            std::fs::write(&ass_path, ass).map_err(|e| format!("write ass: {e}"))?;
            req2.srt_path = Some(ass_path.to_string_lossy().to_string());
            subtitle_file = Some(ass_path);
        } else if let Some(existing) = &req2.srt_path {
            let p = PathBuf::from(existing);
            if p.exists() { subtitle_file = Some(p); } else { req2.with_subtitles = false; }
        } else {
            req2.with_subtitles = false;
        }
    }
    Ok((req2, output, subtitle_file))
}

pub fn finalize_job(db: &State<'_, Db>, job_id: &str, output: &Path, result: Result<(), String>) -> Result<(), String> {
    let conn = db::conn(db);
    match result {
        Ok(()) => {
            let size = std::fs::metadata(output).map(|m| m.len() as i64).ok();
            conn.execute("UPDATE render_jobs SET status='completed', progress=1.0, phase='completed', error_message=NULL, finished_at=?1, updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), job_id]).map_err(|e| e.to_string())?;
            conn.execute("UPDATE generated_videos SET status='completed', output_path=?1, file_size_bytes=?2, error_message=NULL, updated_at=?3 WHERE id=(SELECT video_id FROM render_jobs WHERE id=?4)", rusqlite::params![output.to_string_lossy().to_string(), size, db::now(), job_id]).map_err(|e| e.to_string())?;
            Ok(())
        }
        Err(e) => {
            conn.execute("UPDATE render_jobs SET status='failed', phase='failed', error_message=?1, finished_at=?2, updated_at=?2 WHERE id=?3", rusqlite::params![e, db::now(), job_id]).map_err(|e| e.to_string())?;
            conn.execute("UPDATE generated_videos SET status='failed', error_message=?1, updated_at=?2 WHERE id=(SELECT video_id FROM render_jobs WHERE id=?3)", rusqlite::params![e, db::now(), job_id]).map_err(|e| e.to_string())?;
            Err(e)
        }
    }
}

#[tauri::command]
pub fn create_render_job(app: AppHandle, project_id: String, mut req: RenderRequest, db: State<'_, Db>) -> Result<RenderJob, String> {
    req.project_id = project_id;
    if ffmpeg::locate_ffmpeg().is_none() {
        return Err("FFmpeg not found. Install FFmpeg or download it in Settings > FFmpeg.".into());
    }
    let (req2, output, subtitle) = prepare_request(&app, &req)?;
    let job_id = {
        let conn = db::conn(&db);
        create_job_row(&conn, &req2, &output, subtitle.as_deref())?.0
    };
    queue::pump(&app);
    get_job(&db::conn(&db), &job_id)
}

#[tauri::command]
pub fn enqueue_render_batch(app: AppHandle, project_id: String, requests: Vec<RenderRequest>, db: State<'_, Db>) -> Result<Vec<RenderJob>, String> {
    if requests.is_empty() { return Err("No render requests provided".into()); }
    if requests.len() > 50 { return Err("Batch size is limited to 50 videos".into()); }
    if ffmpeg::locate_ffmpeg().is_none() {
        return Err("FFmpeg not found. Install FFmpeg or download it in Settings > FFmpeg.".into());
    }
    let batch_id = db::new_id();
    let mut ids = Vec::new();
    {
        let conn = db::conn(&db);
        for mut req in requests {
            req.project_id = project_id.clone();
            let (req2, output, subtitle) = prepare_request(&app, &req)?;
            let (job_id, _) = create_job_row(&conn, &req2, &output, subtitle.as_deref())?;
            conn.execute("UPDATE render_jobs SET batch_id=?1 WHERE id=?2", rusqlite::params![batch_id, job_id]).map_err(|e| e.to_string())?;
            ids.push(job_id);
        }
    }
    queue::pump(&app);
    let conn = db::conn(&db);
    ids.iter().map(|id| get_job(&conn, id)).collect()
}

#[tauri::command]
pub fn cancel_render_job(app: AppHandle, id: String, db: State<'_, Db>) -> Result<(), String> {
    queue::cancel_job(&app, &id, &db)
}

#[tauri::command]
pub fn retry_render_job(app: AppHandle, id: String, db: State<'_, Db>) -> Result<RenderJob, String> {
    queue::retry_job(&app, &id, &db)
}

#[tauri::command]
pub fn pause_render_queue(app: AppHandle, db: State<'_, Db>) -> Result<(), String> {
    queue::set_paused(&app, &db, true)
}

#[tauri::command]
pub fn resume_render_queue(app: AppHandle, db: State<'_, Db>) -> Result<(), String> {
    queue::set_paused(&app, &db, false)
}

#[tauri::command]
pub fn get_queue_status(app: AppHandle, db: State<'_, Db>) -> Result<serde_json::Value, String> {
    queue::status(&app, &db)
}

pub fn get_job(conn: &rusqlite::Connection, id: &str) -> Result<RenderJob, String> {
    conn.query_row(
        "SELECT r.id, r.project_id, r.video_id, r.status, r.progress, r.phase, r.error_message, COALESCE(r.output_path, v.output_path), r.created_at, r.updated_at
         FROM render_jobs r LEFT JOIN generated_videos v ON v.id=r.video_id WHERE r.id=?1",
        rusqlite::params![id],
        |r| Ok(RenderJob { id: r.get(0)?, project_id: r.get(1)?, video_id: r.get(2)?, status: r.get(3)?, progress: r.get(4)?, phase: r.get(5)?, error_message: r.get(6)?, output_path: r.get(7)?, created_at: r.get(8)?, updated_at: r.get(9)? })
    ).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_render_jobs(project_id: String, db: State<'_, Db>) -> Result<Vec<RenderJob>, String> {
    let conn = db::conn(&db);
    let mut stmt = conn.prepare("SELECT r.id, r.project_id, r.video_id, r.status, r.progress, r.phase, r.error_message, COALESCE(r.output_path, v.output_path), r.created_at, r.updated_at FROM render_jobs r LEFT JOIN generated_videos v ON v.id=r.video_id WHERE r.project_id=?1 ORDER BY r.created_at DESC LIMIT 100").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![project_id], |r| Ok(RenderJob { id: r.get(0)?, project_id: r.get(1)?, video_id: r.get(2)?, status: r.get(3)?, progress: r.get(4)?, phase: r.get(5)?, error_message: r.get(6)?, output_path: r.get(7)?, created_at: r.get(8)?, updated_at: r.get(9)? })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_req() -> RenderRequest {
        RenderRequest {
            project_id: "p1".into(), audio_path: "song.mp3".into(), footage_path: None, srt_path: None,
            output_name: "out".into(), start_ms: 0, duration_ms: 15000, width: 1080, height: 1920, fps: 30,
            with_subtitles: false, lyrics_text: None, lyric_lines: None, subtitle_style_json: None,
            timeline_segments: None, encoder: None, quality: None,
        }
    }

    #[test]
    fn build_args_without_footage_uses_color_source() {
        let req = base_req();
        let args = build_render_args(&req, Path::new("C:/tmp/out.mp4"), None);
        assert!(args.contains(&"lavfi".to_string()));
        assert!(args.iter().any(|a| a.contains("color=c=black")));
        assert!(args.contains(&"libx264".to_string()));
        assert!(args.last().unwrap().ends_with("out.mp4"));
    }

    #[test]
    fn build_args_with_subtitles_includes_filter() {
        let mut req = base_req();
        req.with_subtitles = true;
        req.srt_path = Some("C:/tmp/lyrics.srt".into());
        let args = build_render_args(&req, Path::new("out.mp4"), None);
        let vf = args.iter().find(|a| a.contains("scale=1080x1920")).cloned().unwrap_or_default();
        assert!(vf.contains("scale=1080x1920"));
    }

    #[test]
    fn write_simple_srt_creates_timed_blocks() {
        let dir = std::env::temp_dir().join("dropflow-test-srt");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("t.srt");
        write_simple_srt("hello\nworld", 4000, &out).unwrap();
        let s = std::fs::read_to_string(&out).unwrap();
        assert!(s.contains("hello"));
        assert!(s.contains("00:00:00,000 --> 00:00:02,000"));
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn encoder_settings_maps_hardware_and_quality() {
        let (nv, _, _) = encoder_settings("nvenc", "draft");
        assert!(nv.contains(&"h264_nvenc".to_string()));
        let (cpu, _, crf) = encoder_settings("cpu", "max");
        assert!(cpu.contains(&"libx264".to_string()));
        assert_eq!(crf, "16");
    }

    #[test]
    fn timed_srt_preserves_explicit_timestamps() {
        let dir = std::env::temp_dir().join("dropflow-test-srt2");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("timed.srt");
        write_timed_srt(&[("first".into(), 1000, 2500), ("second".into(), 3000, 4200)], 5000, &out).unwrap();
        let s = std::fs::read_to_string(&out).unwrap();
        assert!(s.contains("00:00:01,000 --> 00:00:02,500"));
        let _ = std::fs::remove_file(out);
    }
}
