use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager};
use crate::commands::footage::FootageItem;
use crate::db::{self, Db};
use crate::media::{ffmpeg, net};

#[derive(Serialize, Deserialize, Clone)]
pub struct PixabayHit {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub page_url: String,
    pub preview_url: String,
    pub download_url: String,
    pub tags: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_ms: Option<i64>,
    pub media_type: String,
    pub attribution: String,
}

#[derive(Serialize)]
pub struct PixabaySearchResult {
    pub total: i64,
    pub hits: Vec<PixabayHit>,
}

fn api_key(conn: &rusqlite::Connection) -> Result<String, String> {
    let key = db::get_setting(conn, "pixabay_api_key")
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
        .unwrap_or_default();
    if key.is_empty() {
        return Err("Add your free Pixabay API key in Settings > Pixabay first".into());
    }
    Ok(key)
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn video_variant(v: &serde_json::Value) -> Option<(&str, &serde_json::Value)> {
    for (name, key) in [("large", "large"), ("medium", "medium"), ("small", "small"), ("tiny", "tiny")] {
        if let Some(item) = v.get("videos").and_then(|v| v.get(key)) {
            if item.get("url").and_then(|u| u.as_str()).is_some() {
                return Some((name, item));
            }
        }
    }
    None
}

#[tauri::command]
pub async fn pixabay_search(app: AppHandle, query: String, media_type: String, per_page: Option<i64>) -> Result<PixabaySearchResult, String> {
    tauri::async_runtime::spawn_blocking(move || pixabay_search_blocking(app, query, media_type, per_page))
        .await.map_err(|e| format!("Pixabay search failed: {e}"))?
}

fn pixabay_search_blocking(app: AppHandle, query: String, media_type: String, per_page: Option<i64>) -> Result<PixabaySearchResult, String> {
    let db_state = app.try_state::<Db>().ok_or_else(|| "Database unavailable".to_string())?;
    let (key, page_size) = {
        let conn = db::conn(&db_state);
        (api_key(&conn)?, per_page.unwrap_or(20).clamp(3, 50))
    };
    let kind = if media_type == "images" { "images" } else { "videos" };
    let base = if kind == "images" { "https://pixabay.com/api/" } else { "https://pixabay.com/api/videos/" };
    let url = format!("{base}?key={}&q={}&per_page={}&safesearch=true", url_encode(&key), url_encode(query.trim()), page_size);
    let data: serde_json::Value = net::fetch_json::<serde_json::Value>(&url)?;
    if let Some(err) = data.get("error").and_then(|e| e.as_str()) {
        return Err(format!("Pixabay API error: {err}"));
    }
    let hits = data.get("hits").and_then(|h| h.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for h in hits {
        let id = h.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let author = h.get("user").and_then(|v| v.as_str()).unwrap_or("Pixabay creator").to_string();
        let page_url = h.get("pageURL").and_then(|v| v.as_str()).unwrap_or("https://pixabay.com").to_string();
        let title = h.get("title").or_else(|| h.get("tags")).and_then(|v| v.as_str()).unwrap_or("Untitled").to_string();
        let tags = h.get("tags").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let (preview_url, download_url, width, height, duration_ms) = if kind == "videos" {
            match video_variant(&h) {
                Some((_, variant)) => {
                    let dur = h.get("duration").and_then(|v| v.as_i64()).map(|s| s * 1000);
                    let thumb = h.get("videos").and_then(|v| v.get("medium")).and_then(|v| v.get("thumbnail"))
                        .or_else(|| h.get("thumbnail"))
                        .and_then(|v| v.as_str()).unwrap_or("").to_string();
                    (thumb, variant.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                     variant.get("width").and_then(|v| v.as_i64()), variant.get("height").and_then(|v| v.as_i64()), dur)
                }
                None => continue,
            }
        } else {
            let thumb = h.get("previewURL").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let dl = h.get("largeImageURL").or_else(|| h.get("webformatURL")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            (thumb, dl, h.get("imageWidth").and_then(|v| v.as_i64()), h.get("imageHeight").and_then(|v| v.as_i64()), None)
        };
        if download_url.is_empty() { continue; }
        out.push(PixabayHit {
            id, title: title.clone(), author: author.clone(), page_url: page_url.clone(), preview_url, download_url,
            tags, width, height, duration_ms, media_type: kind.into(),
            attribution: format!("{title} by {author} (Pixabay) — {page_url}"),
        });
    }
    Ok(PixabaySearchResult { total: data.get("totalHits").and_then(|v| v.as_i64()).unwrap_or(out.len() as i64), hits: out })
}

#[tauri::command]
pub async fn pixabay_download(app: AppHandle, project_id: String, hit: PixabayHit) -> Result<FootageItem, String> {
    tauri::async_runtime::spawn_blocking(move || download_hit_blocking(app, project_id, hit))
        .await.map_err(|e| format!("Pixabay download task failed: {e}"))?
}

fn download_hit_blocking(app: AppHandle, project_id: String, hit: PixabayHit) -> Result<FootageItem, String> {
    let url = hit.download_url.clone();
    let dest_dir = db::app_data_dir(&app)?.join("projects").join(&project_id).join("footage");
    fs::create_dir_all(&dest_dir).map_err(|e| format!("create footage dir: {e}"))?;
    let id = db::new_id();
    let ext = if hit.media_type == "images" {
        // Pixabay largeImageURL usually ends in .jpg; accept a real video for video hits.
        Path::new(&url).extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_lowercase()
    } else { "mp4".to_string() };
    let ext = if hit.media_type == "videos" && ext != "mp4" { "mp4".into() } else { ext };
    let dest = dest_dir.join(format!("{}-pixabay-{}.{}", &id[..8], hit.id, ext));
    let mut last_emit = 0u64;
    net::download_to_file(&url, &dest, |done, total| {
        if done.saturating_sub(last_emit) >= 256 * 1024 || total.map(|t| done >= t).unwrap_or(false) {
            last_emit = done;
            let _ = app.emit("pixabay-download-progress", serde_json::json!({"hitId": hit.id, "downloaded": done, "total": total}));
        }
    })?;
    let duration_ms = if hit.media_type == "videos" { ffmpeg::probe_duration_ms(&dest).or(hit.duration_ms) } else { None };
    let db_state = app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?;
    let conn = db::conn(&db_state);
    let now = db::now();
    conn.execute(
        "INSERT INTO footage(id,project_id,source,file_path,original_url,pixabay_id,duration_ms,width,height,category,tags,license_info,attribution,is_shared,favorite,created_at,updated_at)
         VALUES (?1,?2,'pixabay',?3,?4,?5,?6,?7,?8,'pixabay',?9,'Pixabay Content License (free commercial use; no attribution required)',?10,0,0,?11,?11)",
        rusqlite::params![id, project_id, dest.to_string_lossy().to_string(), hit.page_url, hit.id,
            duration_ms, hit.width, hit.height, hit.tags, hit.attribution, now],
    ).map_err(|e| e.to_string())?;
    Ok(FootageItem {
        id, project_id: Some(project_id), source: "pixabay".into(), file_path: dest.to_string_lossy().to_string(),
        duration_ms, width: hit.width, height: hit.height, created_at: now,
    })
}
