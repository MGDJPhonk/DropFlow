use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use crate::commands::render::{self, RenderJob, RenderRequest};
use crate::db::{self, Db};
use crate::media::{ffmpeg, net, subtitles};
use crate::render::timeline;

pub struct QueueState {
    pub paused: AtomicBool,
    children: Mutex<HashMap<String, Arc<Mutex<Child>>>>,
}

impl QueueState {
    pub fn new(paused: bool) -> Self {
        Self { paused: AtomicBool::new(paused), children: Mutex::new(HashMap::new()) }
    }
}

fn setting_bool(conn: &rusqlite::Connection, key: &str, default: bool) -> bool {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}
fn setting_i64(conn: &rusqlite::Connection, key: &str, default: i64) -> i64 {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_i64())
        .unwrap_or(default)
}
fn setting_string(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| default.to_string())
}

/// Recovers jobs interrupted by a crash or restart, then starts the pump.
pub fn startup_recovery(app: &AppHandle) {
    if let Some(db_state) = app.try_state::<Db>() {
        let conn = db::conn(&db_state);
        let _ = conn.execute(
            "UPDATE render_jobs SET status='queued', phase='recovered after restart', progress=0 WHERE status='running'",
            [],
        );
        let _ = conn.execute(
            "UPDATE generated_videos SET status='queued' WHERE status='running'",
            [],
        );
    }
    pump(app);
}

/// Launches queued jobs up to the configured parallelism limit.
pub fn pump(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<QueueState>>() else { return };
    if state.paused.load(Ordering::Relaxed) { return; }
    let Some(db_state) = app.try_state::<Db>() else { return };
    let jobs = {
        let conn = db::conn(&db_state);
        let paused = setting_bool(&conn, "queue_paused", false);
        if paused { state.paused.store(true, Ordering::Relaxed); return; }
        let max_parallel = setting_i64(&conn, "max_parallel_jobs", 2).clamp(1, 8);
        let running: i64 = conn.query_row("SELECT COUNT(*) FROM render_jobs WHERE status='running'", [], |r| r.get(0)).unwrap_or(0);
        let slots = (max_parallel - running).max(0);
        if slots == 0 { return; }
        let mut stmt = match conn.prepare("SELECT id FROM render_jobs WHERE status='queued' ORDER BY created_at ASC LIMIT ?1") {
            Ok(s) => s,
            Err(_) => return,
        };
        stmt.query_map([slots], |r| r.get::<_, String>(0))
            .ok()
            .map(|rows| rows.filter_map(|r| r.ok()).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    for job_id in jobs {
        let app_clone = (*app).clone();
        let state_clone = state.inner().clone();
        tauri::async_runtime::spawn_blocking(move || execute_job(&app_clone, &state_clone, &job_id));
    }
}

fn job_config(conn: &rusqlite::Connection, job_id: &str) -> Result<RenderRequest, String> {
    let raw: Option<String> = conn.query_row("SELECT config_json FROM render_jobs WHERE id=?1", [job_id], |r| r.get::<_, Option<String>>(0)).ok().flatten();
    let raw = match raw {
        Some(s) => s,
        None => conn.query_row("SELECT config_json FROM generated_videos WHERE id=(SELECT video_id FROM render_jobs WHERE id=?1)", [job_id], |r| r.get::<_, Option<String>>(0))
            .map_err(|e| e.to_string())?.ok_or_else(|| "Missing stored render config".to_string())?,
    };
    serde_json::from_str(&raw).map_err(|e| format!("invalid render config: {e}"))
}

fn detect_encoders(ffmpeg_path: &str) -> Vec<String> {
    let Ok(out) = Command::new(ffmpeg_path).args(["-hide_banner", "-encoders"]).output() else { return Vec::new(); };
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    ["h264_nvenc", "h264_qsv", "h264_amf", "h264_videotoolbox", "libx264"]
        .iter().filter(|e| s.contains(**e)).map(|e| e.to_string()).collect()
}

fn choose_encoder(conn: &rusqlite::Connection, available: &[String], override_pref: Option<&str>) -> String {
    let default_pref = setting_string(conn, "hw_accel", "auto");
    let pref = override_pref.filter(|p| !p.trim().is_empty() && *p != "auto")
        .unwrap_or(default_pref.as_str());
    let map = [
        ("nvenc", "h264_nvenc"), ("qsv", "h264_qsv"), ("amf", "h264_amf"), ("videotoolbox", "h264_videotoolbox"),
    ];
    if pref != "auto" {
        if let Some((_, enc)) = map.iter().find(|(k, _)| *k == pref) {
            if available.iter().any(|a| a == enc) { return (*enc).to_string(); }
        }
        if pref == "cpu" { return "libx264".into(); }
    }
    for (_, enc) in map {
        if available.iter().any(|a| a == enc) { return (*enc).to_string(); }
    }
    "libx264".into()
}

fn encoder_flag(enc: &str) -> &'static str {
    match enc {
        "h264_nvenc" => "nvenc", "h264_qsv" => "qsv", "h264_amf" => "amf", "h264_videotoolbox" => "videotoolbox",
        _ => "cpu",
    }
}

fn disk_preflight(output: &std::path::Path, req: &RenderRequest) -> Result<(), String> {
    let free = net::available_space_bytes(output)?;
    let est_bytes = (req.duration_ms.max(1000) as u64) * 200 * 1024 + 64 * 1024 * 1024;
    if free < est_bytes {
        return Err(format!("Not enough free disk space: {:.0} MB available, at least {:.0} MB recommended", free / 1_048_576, est_bytes / 1_048_576));
    }
    Ok(())
}

fn is_canceled(conn: &rusqlite::Connection, job_id: &str) -> bool {
    conn.query_row("SELECT status FROM render_jobs WHERE id=?1", [job_id], |r| r.get::<_, String>(0))
        .map(|s| s == "canceled").unwrap_or(true)
}

fn execute_job(app: &AppHandle, state: &Arc<QueueState>, job_id: &str) {
    let (req, output, subtitle, quality, encoder_pref, fallback) = {
        let Some(db_state) = app.try_state::<Db>() else { return };
        let conn = db::conn(&db_state);
        if state.paused.load(Ordering::Relaxed) || is_canceled(&conn, job_id) { return; }
        let req = match job_config(&conn, job_id) {
            Ok(r) => r,
            Err(e) => { drop(conn); let _ = render::finalize_job(&db_state, job_id, std::path::Path::new(""), Err(e)); return; }
        };
        let output_str: Option<String> = conn.query_row("SELECT output_path FROM render_jobs WHERE id=?1", [job_id], |r| r.get::<_, Option<String>>(0)).ok().flatten();
        let output = match output_str {
            Some(s) if !s.is_empty() => std::path::PathBuf::from(s),
            _ => {
                drop(conn);
                let _ = render::finalize_job(&db_state, job_id, std::path::Path::new(""), Err("Missing output path".into()));
                return;
            }
        };
        let subtitle = req.srt_path.as_ref().filter(|p| std::path::Path::new(p).exists()).map(std::path::PathBuf::from);
        let quality = req.quality.clone().filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| setting_string(&conn, "render_quality", "high"));
        let encoder_pref = req.encoder.clone().filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| setting_string(&conn, "hw_accel", "auto"));
        let fallback = setting_bool(&conn, "hwaccel_fallback", true);
        let _ = conn.execute("UPDATE render_jobs SET status='running', phase='preparing', attempts=attempts+1, started_at=?1, finished_at=NULL, error_message=NULL, updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), job_id]);
        let _ = conn.execute("UPDATE generated_videos SET status='rendering', error_message=NULL, updated_at=?1 WHERE id=(SELECT video_id FROM render_jobs WHERE id=?2)", rusqlite::params![db::now(), job_id]);
        (req, output, subtitle, quality, encoder_pref, fallback)
    };
    render::emit_progress(app, job_id, 0.01, "preparing");

    let result = run_job(app, state, job_id, &req, &output, subtitle.as_deref(), &quality, &encoder_pref, fallback);
    if let Some(db_state) = app.try_state::<Db>() {
        let _ = render::finalize_job(&db_state, job_id, &output, result);
        let phase = db::conn(&db_state).query_row("SELECT status FROM render_jobs WHERE id=?1", [job_id], |r| r.get::<_, String>(0)).unwrap_or_else(|_| "failed".into());
        render::emit_progress(app, job_id, if phase == "completed" { 1.0 } else { 0.0 }, &phase);
    }
    pump(app);
}

fn run_job(
    app: &AppHandle, state: &Arc<QueueState>, job_id: &str, req: &RenderRequest, output: &std::path::Path,
    subtitle: Option<&std::path::Path>, quality: &str, encoder_pref: &str, fallback: bool,
) -> Result<(), String> {
    let ff = ffmpeg::locate_ffmpeg().ok_or_else(|| "FFmpeg not found".to_string())?;
    disk_preflight(output, req)?;
    let available = detect_encoders(&ff.path);
    let db_state = app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?;
    let encoder = {
        let conn = db::conn(&db_state);
        choose_encoder(&conn, &available, req.encoder.as_deref())
    };
    let flag = encoder_flag(&encoder);

    let mut attempts = vec![flag.to_string()];
    if flag != "cpu" && fallback && (req.encoder.as_deref().unwrap_or("auto") == "auto" || encoder_pref == "auto") {
        attempts.push("cpu".into());
    }

    let mut last_err = String::new();
    for (idx, enc) in attempts.iter().enumerate() {
        if let Some(db_state) = app.try_state::<Db>() {
            if is_canceled(&db::conn(&db_state), job_id) { return Err("Render canceled".into()); }
        }
        let args = if let Some(segs) = &req.timeline_segments {
            let srt_filter = if req.with_subtitles {
                subtitle.map(|p| subtitles::SubtitleStyle::filter_for(
                    p, &subtitles::SubtitleStyle::from_setting(req.subtitle_style_json.as_deref())))
            } else { None };
            timeline::build_timeline_args(segs, req.width, req.height, req.fps, std::path::Path::new(&req.audio_path), req.start_ms, req.duration_ms, srt_filter.as_deref(), enc, quality, output)?
        } else {
            render::build_render_args_with(req, output, subtitle, enc, quality)
        };
        let mut full_args = vec!["-progress".to_string(), "pipe:1".to_string(), "-nostats".to_string()];
        full_args.extend(args);
        let mut child = Command::new(&ff.path)
            .args(&full_args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to start ffmpeg: {e}"))?;
        let stderr = child.stderr.take().unwrap();
        let stdout = child.stdout.take();
        let child_arc = Arc::new(Mutex::new(child));
        if let Ok(mut map) = state.children.lock() { map.insert(job_id.to_string(), child_arc.clone()); }
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_clone = stderr_buf.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut chunk = [0u8; 4096];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut buf = stderr_clone.lock().unwrap();
                        buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                        if buf.len() > 16_384 { let split = buf.len() - 16_384; buf.drain(..split); }
                    }
                }
            }
        });
        let total_ms = req.duration_ms.max(1) as f64;
        let mut lines_seen = 0u32;
        let mut canceled = false;
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(val) = line.strip_prefix("out_time_ms=").or_else(|| line.strip_prefix("out_time_us=")) {
                    if let Ok(us) = val.trim().parse::<f64>() {
                        let p = (us / 1000.0 / total_ms).clamp(0.0, 0.99);
                        render::emit_progress(app, job_id, p, "encoding");
                        if let Some(db_state) = app.try_state::<Db>() {
                            let conn = db::conn(&db_state);
                            let _ = conn.execute("UPDATE render_jobs SET progress=?1, phase='encoding', updated_at=?2 WHERE id=?3", rusqlite::params![p, db::now(), job_id]);
                        }
                    }
                }
                lines_seen += 1;
                if lines_seen % 25 == 0 {
                    if let Some(db_state) = app.try_state::<Db>() {
                        if is_canceled(&db::conn(&db_state), job_id) {
                            canceled = true;
                            if let Ok(mut map) = state.children.lock() {
                                if let Some(arc) = map.remove(job_id) {
                                    if let Ok(mut c) = arc.lock() { let _ = c.kill(); let _ = c.wait(); }
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        let status = {
            let mut map = state.children.lock().unwrap();
            if let Some(arc) = map.remove(job_id) {
                arc.lock().ok().and_then(|mut c| c.wait().ok())
            } else { None }
        };
        if canceled { return Err("Render canceled".into()); }
        let ok = status.map(|s| s.success()).unwrap_or(false);
        if ok && output.exists() && std::fs::metadata(output).map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(());
        }
        let tail = stderr_buf.lock().unwrap().clone();
        last_err = if tail.trim().is_empty() {
            format!("FFmpeg failed with encoder {enc} (status {status:?})")
        } else {
            let lines: Vec<&str> = tail.lines().rev().take(6).collect();
            format!("FFmpeg ({enc}) failed: {}", lines.into_iter().rev().collect::<Vec<_>>().join(" | "))
        };
        if idx + 1 < attempts.len() {
            render::emit_progress(app, job_id, 0.02, "fallback to CPU");
        }
    }
    Err(last_err)
}

pub fn cancel_job(app: &AppHandle, id: &str, db: &State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(db);
    conn.execute("UPDATE render_jobs SET status='canceled', phase='canceled', finished_at=?1, updated_at=?1 WHERE id=?2 AND status IN ('queued','running')", rusqlite::params![db::now(), id]).map_err(|e| e.to_string())?;
    conn.execute("UPDATE generated_videos SET status='canceled', updated_at=?1 WHERE id=(SELECT video_id FROM render_jobs WHERE id=?2)", rusqlite::params![db::now(), id]).map_err(|e| e.to_string())?;
    drop(conn);
    if let Some(state) = app.try_state::<Arc<QueueState>>() {
        if let Ok(mut map) = state.children.lock() {
            if let Some(arc) = map.remove(id) {
                if let Ok(mut child) = arc.lock() { let _ = child.kill(); let _ = child.wait(); }
            }
        }
    }
    render::emit_progress(app, id, 0.0, "canceled");
    pump(app);
    Ok(())
}

pub fn retry_job(app: &AppHandle, id: &str, db: &State<'_, Db>) -> Result<RenderJob, String> {
    let (project_id, req, old_output) = {
        let conn = db::conn(db);
        let project_id: String = conn.query_row("SELECT project_id FROM render_jobs WHERE id=?1", [id], |r| r.get(0)).map_err(|e| e.to_string())?;
        let req = job_config(&conn, id)?;
        let old_output: Option<String> = conn.query_row("SELECT output_path FROM render_jobs WHERE id=?1", [id], |r| r.get(0)).ok().flatten();
        (project_id, req, old_output)
    };
    let out_dir = db::app_data_dir(app)?.join("projects").join(&project_id).join("exports");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let safe: String = req.output_name.chars().map(|c| if c.is_alphanumeric() || c=='-'||c=='_' { c } else { '_' }).collect();
    let output = out_dir.join(format!("{}-{}.mp4", safe, &db::new_id()[..8]));
    let _ = old_output;
    {
        let conn = db::conn(db);
        conn.execute("UPDATE render_jobs SET status='queued', progress=0, phase='queued', error_message=NULL, started_at=NULL, finished_at=NULL, output_path=?1, updated_at=?2 WHERE id=?3", rusqlite::params![output.to_string_lossy().to_string(), db::now(), id]).map_err(|e| e.to_string())?;
        conn.execute("UPDATE generated_videos SET status='queued', output_path=?1, error_message=NULL, updated_at=?2 WHERE id=(SELECT video_id FROM render_jobs WHERE id=?3)", rusqlite::params![output.to_string_lossy().to_string(), db::now(), id]).map_err(|e| e.to_string())?;
    }
    pump(app);
    Ok(render::get_job(&db::conn(db), id)?)
}

pub fn set_paused(app: &AppHandle, db: &State<'_, Db>, paused: bool) -> Result<(), String> {
    {
        let conn = db::conn(db);
        db::set_setting(&conn, "queue_paused", if paused { "true" } else { "false" })?;
    }
    if let Some(state) = app.try_state::<Arc<QueueState>>() {
        state.paused.store(paused, Ordering::Relaxed);
    }
    let _ = app.emit("queue-state", serde_json::json!({"paused": paused}));
    if !paused { pump(app); }
    Ok(())
}

pub fn status(app: &AppHandle, db: &State<'_, Db>) -> Result<serde_json::Value, String> {
    let conn = db::conn(db);
    let count = |status: &str| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM render_jobs WHERE status=?1", [status], |r| r.get(0)).unwrap_or(0)
    };
    let data_dir = db::app_data_dir(app)?;
    let free = net::available_space_bytes(&data_dir).unwrap_or(0);
    let paused = setting_bool(&conn, "queue_paused", false)
        || app.try_state::<Arc<QueueState>>().map(|s| s.paused.load(Ordering::Relaxed)).unwrap_or(false);
    Ok(serde_json::json!({
        "paused": paused,
        "running": count("running"),
        "queued": count("queued"),
        "completed": count("completed"),
        "failed": count("failed"),
        "canceled": count("canceled"),
        "max_parallel_jobs": setting_i64(&conn, "max_parallel_jobs", 2),
        "free_disk_bytes": free,
        "ffmpeg": ffmpeg::locate_ffmpeg().map(|f| f.path),
    }))
}
