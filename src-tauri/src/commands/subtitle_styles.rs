use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;
use tauri::{AppHandle, State};
use crate::db::{self, Db};
use crate::media::{ffmpeg, subtitles};

#[derive(Serialize, Deserialize, Clone)]
pub struct SubtitleStyleRecord {
    pub id: String,
    pub name: String,
    pub config: subtitles::SubtitleStyle,
    pub is_default: bool,
    pub created_at: String,
}

fn presets() -> Vec<(&'static str, subtitles::SubtitleStyle)> {
    vec![
        ("Clean White", subtitles::SubtitleStyle::default()),
        ("Bold Impact", subtitles::SubtitleStyle {
            font_size: 72, outline: 5, bold: true, margin_v: 160, ..Default::default()
        }),
        ("Neon Karaoke", subtitles::SubtitleStyle {
            font_name: "Arial".into(), font_size: 60, karaoke: true, karaoke_color: "#7C8CFF".into(),
            outline: 4, margin_v: 180, ..Default::default()
        }),
        ("Cinematic Box", subtitles::SubtitleStyle {
            font_size: 46, border_style: 3, back_color: "#000000".into(), outline: 0, shadow: 0,
            bold: false, margin_v: 110, ..Default::default()
        }),
    ]
}

fn seed(conn: &rusqlite::Connection) -> Result<(), String> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM subtitle_styles", [], |r| r.get(0)).unwrap_or(0);
    if count > 0 { return Ok(()); }
    let now = db::now();
    for (idx, (name, style)) in presets().into_iter().enumerate() {
        let cfg = serde_json::to_string(&style).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO subtitle_styles(id,name,config_json,is_default,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
            rusqlite::params![db::new_id(), name, cfg, if idx == 0 { 1 } else { 0 }, now],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn list_subtitle_styles(db: State<'_, Db>) -> Result<Vec<SubtitleStyleRecord>, String> {
    let conn = db::conn(&db);
    seed(&conn)?;
    let mut stmt = conn.prepare("SELECT id,name,config_json,is_default,created_at FROM subtitle_styles ORDER BY is_default DESC, name ASC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok((
        r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
        r.get::<_, i64>(3)? != 0, r.get::<_, String>(4)?,
    ))).map_err(|e| e.to_string())?;
    rows.map(|row| {
        let (id, name, cfg, is_default, created_at) = row.map_err(|e| e.to_string())?;
        Ok(SubtitleStyleRecord { id, name, config: serde_json::from_str(&cfg).unwrap_or_default(), is_default, created_at })
    }).collect()
}

#[tauri::command]
pub fn save_subtitle_style(name: String, config: subtitles::SubtitleStyle, db: State<'_, Db>) -> Result<SubtitleStyleRecord, String> {
    if name.trim().is_empty() { return Err("Style name is required".into()); }
    let conn = db::conn(&db);
    let now = db::now();
    let id = db::new_id();
    let cfg = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO subtitle_styles(id,name,config_json,is_default,created_at,updated_at) VALUES (?1,?2,?3,0,?4,?4)",
        rusqlite::params![id, name.trim(), cfg, now]).map_err(|e| e.to_string())?;
    Ok(SubtitleStyleRecord { id, name: name.trim().to_string(), config, is_default: false, created_at: now })
}

#[tauri::command]
pub fn delete_subtitle_style(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    conn.execute("DELETE FROM subtitle_styles WHERE id=?1 AND is_default=0", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_active_subtitle_style(db: State<'_, Db>) -> Result<subtitles::SubtitleStyle, String> {
    let conn = db::conn(&db);
    let raw = db::get_setting(&conn, "subtitle_style");
    Ok(subtitles::SubtitleStyle::from_setting(raw.as_deref()))
}

#[tauri::command]
pub fn set_active_subtitle_style(config: subtitles::SubtitleStyle, db: State<'_, Db>) -> Result<subtitles::SubtitleStyle, String> {
    let cfg = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    db::set_setting(&db::conn(&db), "subtitle_style", &cfg)?;
    Ok(config)
}

#[tauri::command]
pub fn list_system_fonts() -> Result<Vec<String>, String> {
    let mut fonts: Vec<String> = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(dir) = fs::read_dir("C:\\Windows\\Fonts") {
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(stem) = name.rsplit_once('.').map(|(s, _)| s) {
                    if name.to_lowercase().ends_with(".ttf") || name.to_lowercase().ends_with(".otf") {
                        fonts.push(stem.to_string());
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("system_profiler").args(["SPFontsDataType"]).output() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(rest) = line.trim().strip_prefix("Full Name: ") {
                    fonts.push(rest.to_string());
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("fc-list").arg(":").arg("family").output() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                for fam in line.split(',') {
                    let f = fam.trim().to_string();
                    if !f.is_empty() { fonts.push(f); }
                }
            }
        }
    }
    fonts.sort();
    fonts.dedup();
    // Ensure popular choices are present even if OS font enumeration fails.
    for fallback in ["Arial", "Inter", "Helvetica", "DejaVu Sans", "Segoe UI", "Montserrat", "Impact", "Georgia"] {
        if !fonts.iter().any(|f| f.eq_ignore_ascii_case(fallback)) { fonts.push(fallback.into()); }
    }
    fonts.sort();
    Ok(fonts.into_iter().take(400).collect())
}

/// Renders a real PNG frame with FFmpeg + libass so users preview their exact subtitle style.
#[tauri::command]
pub fn render_subtitle_preview(
    app: AppHandle, config: subtitles::SubtitleStyle, sample_text: String,
    width: Option<i64>, height: Option<i64>,
) -> Result<String, String> {
    let ff = ffmpeg::locate_ffmpeg().ok_or_else(|| "FFmpeg not found".to_string())?;
    let w = width.unwrap_or(540).clamp(240, 1080);
    let h = height.unwrap_or(960).clamp(240, 1920);
    let dir = db::app_data_dir(&app)?.join("cache").join("subtitle-preview");
    fs::create_dir_all(&dir).map_err(|e| format!("create preview dir: {e}"))?;
    let ass_path = dir.join("preview.ass");
    let png_path = dir.join("preview.png");
    let text = if sample_text.trim().is_empty() { "Your lyrics appear here".to_string() } else { sample_text };
    let ass = subtitles::build_ass_for_size(&[(text, 0, 4000)], &config, w, h);
    fs::write(&ass_path, ass).map_err(|e| format!("write ass preview: {e}"))?;
    let vf = format!("scale={w}:{h},{}", subtitles::SubtitleStyle::ass_filter(&ass_path));
    let out = Command::new(&ff.path)
        .args(["-y", "-f", "lavfi", "-i", "color=c=#14141c:s=540x960:d=1:r=1", "-frames:v", "1", "-vf", &vf])
        .arg(&png_path)
        .output()
        .map_err(|e| format!("run ffmpeg preview: {e}"))?;
    if !out.status.success() {
        return Err(format!("Subtitle preview failed: {}", String::from_utf8_lossy(&out.stderr).lines().rev().take(4).collect::<Vec<_>>().join(" | ")));
    }
    Ok(png_path.to_string_lossy().to_string())
}
