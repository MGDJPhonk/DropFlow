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
            font_size: 46, border_style: 3, back_color: "#000000".into(), outline_color: "#000000".into(),
            outline: 12, shadow: 0, bold: false, margin_v: 110, ..Default::default()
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

/// Duration in seconds of the sample karaoke line rendered into the preview ASS.
const PREVIEW_LINE_MS: i64 = 4000;

/// Renders one preview PNG to a unique path so the webview never reuses a cached `<img>` URL.
pub fn render_preview_png(
    ffmpeg_path: &std::path::Path, dir: &std::path::Path, config: &subtitles::SubtitleStyle,
    sample_text: &str, w: i64, h: i64,
) -> Result<std::path::PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("create preview dir: {e}"))?;
    // Unique file names are essential: with a fixed preview.png path React sees the same src
    // string and the webview never reloads the new frame.
    let uid = db::new_id();
    let stem = format!("preview-{}", &uid[..12]);
    let ass_path = dir.join(format!("{stem}.ass"));
    let png_path = dir.join(format!("{stem}.png"));
    let text = if sample_text.trim().is_empty() { "Your lyrics appear here".to_string() } else { sample_text.to_string() };
    let ass = subtitles::build_ass_for_size(&[(text, 0, PREVIEW_LINE_MS)], config, w, h);
    fs::write(&ass_path, ass).map_err(|e| format!("write ass preview: {e}"))?;
    let vf = format!("scale={w}:{h},{}", subtitles::SubtitleStyle::ass_filter(&ass_path));

    let mut cmd = Command::new(ffmpeg_path);
    cmd.args(["-y", "-f", "lavfi", "-i", &format!("color=c=#14141c:s={w}x{h}:d=4:r=30")]);
    if config.karaoke {
        // At t=0 every syllable is still in SecondaryColour (base colour), hiding karaoke_color.
        // Capture the mid-line frame (~half the syllables highlighted) so karaoke_color is visible.
        let mid_secs = (PREVIEW_LINE_MS as f64) / 2000.0;
        cmd.args(["-ss", &format!("{mid_secs:.2}")]);
    }
    cmd.args(["-frames:v", "1", "-update", "1", "-vf", &vf]).arg(&png_path);
    let out = cmd.output().map_err(|e| format!("run ffmpeg preview: {e}"))?;
    if !out.status.success() {
        return Err(format!("Subtitle preview failed: {}", String::from_utf8_lossy(&out.stderr).lines().rev().take(4).collect::<Vec<_>>().join(" | ")));
    }

    // Best-effort cleanup of stale preview files (>10 min old) so the cache folder stays small
    // without deleting files an in-flight or recently completed preview might still reference.
    if let Ok(entries) = fs::read_dir(dir) {
        let now = std::time::SystemTime::now();
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with("preview-") { continue; }
            let old = entry.metadata().and_then(|m| m.modified()).ok()
                .and_then(|t| now.duration_since(t).ok())
                .map(|age| age.as_secs() > 600).unwrap_or(false);
            if old { let _ = fs::remove_file(&p); }
        }
    }

    Ok(png_path)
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
    let png = render_preview_png(std::path::Path::new(&ff.path), &dir, &config, &sample_text, w, h)?;
    Ok(png.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_rgb(ff: &std::path::Path, png: &std::path::Path, w: usize, h: usize) -> Vec<u8> {
        let out = Command::new(ff)
            .args(["-v", "error", "-i"]).arg(png)
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output().expect("decode preview png");
        assert!(out.status.success(), "png decode failed: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.stdout.len(), w * h * 3, "unexpected decoded RGB size");
        out.stdout
    }

    fn count_near(buf: &[u8], target: (u8, u8, u8), tol: i32) -> usize {
        buf.chunks_exact(3).filter(|p| {
            (p[0] as i32 - target.0 as i32).abs() <= tol
                && (p[1] as i32 - target.1 as i32).abs() <= tol
                && (p[2] as i32 - target.2 as i32).abs() <= tol
        }).count()
    }

    #[test]
    fn smoke_real_ffmpeg_preview_cache_busting_and_karaoke_highlight() {
        if std::env::var("DROPFLOW_FFMPEG_SMOKE").is_err() { return; }
        let ff = ffmpeg::locate_ffmpeg().expect("FFmpeg not found");
        let ff_path = std::path::PathBuf::from(&ff.path);
        let dir = std::env::temp_dir().join(format!("dropflow-smoke-previews-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        // 1. Same config rendered twice yields distinct paths (cache-busting for <img> src).
        let base = subtitles::SubtitleStyle::default();
        let p1 = render_preview_png(&ff_path, &dir, &base, "Feeling like a summer night", 360, 640).unwrap();
        let p2 = render_preview_png(&ff_path, &dir, &base, "Feeling like a summer night", 360, 640).unwrap();
        assert_ne!(p1, p2, "each preview render must return a unique path");
        assert!(p1.exists() && p2.exists());

        // 2. Karaoke preview at mid-line shows BOTH base primary_color and karaoke_color highlight.
        let k = subtitles::SubtitleStyle {
            karaoke: true, primary_color: "#FF2020".into(), karaoke_color: "#20FF40".into(),
            outline: 0, shadow: 0, font_size: 60, ..Default::default()
        };
        let kp = render_preview_png(&ff_path, &dir, &k, "ONE TWO THREE FOUR", 360, 640).unwrap();
        let kbuf = decode_rgb(&ff_path, &kp, 360, 640);
        let red_px = count_near(&kbuf, (255, 32, 32), 45);
        let green_px = count_near(&kbuf, (32, 255, 64), 45);
        assert!(green_px > 80, "karaoke highlight color must be visible in preview (got {green_px} green px)");
        assert!(red_px > 80, "base primary color must still be visible alongside highlight (got {red_px} red px)");

        // 3. Changing shadow renders a visibly different frame with BackColour shadow pixels.
        let s0 = subtitles::SubtitleStyle {
            shadow: 0, outline: 0, back_color: "#FF00FF".into(), primary_color: "#FFFFFF".into(),
            alignment: 5, ..Default::default()
        };
        let s12 = subtitles::SubtitleStyle { shadow: 14, ..s0.clone() };
        let ps0 = render_preview_png(&ff_path, &dir, &s0, "SHADOW CHECK", 360, 640).unwrap();
        let ps12 = render_preview_png(&ff_path, &dir, &s12, "SHADOW CHECK", 360, 640).unwrap();
        assert_ne!(ps0, ps12);
        let m0 = count_near(&decode_rgb(&ff_path, &ps0, 360, 640), (255, 0, 255), 40);
        let m12 = count_near(&decode_rgb(&ff_path, &ps12, 360, 640), (255, 0, 255), 40);
        assert!(m12 > m0 + 50, "shadow=14 should render more shadow pixels than shadow=0 ({m12} vs {m0})");

        // 4. Presets render distinct frames (and Cinematic Box draws a real visible box).
        let box_cfg = presets().into_iter().find(|(n, _)| *n == "Cinematic Box").unwrap().1;
        let clean_cfg = presets().into_iter().find(|(n, _)| *n == "Clean White").unwrap().1;
        let pb = render_preview_png(&ff_path, &dir, &box_cfg, "Feeling like a summer night", 360, 640).unwrap();
        let pc = render_preview_png(&ff_path, &dir, &clean_cfg, "Feeling like a summer night", 360, 640).unwrap();
        let bb = fs::read(&pb).unwrap();
        let bc = fs::read(&pc).unwrap();
        assert_ne!(bb, bc, "different presets must produce different preview images");

        let _ = fs::remove_dir_all(&dir);
    }
}
