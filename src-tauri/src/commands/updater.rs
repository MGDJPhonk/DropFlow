use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use crate::db::{self, Db};
use crate::media::net;

#[derive(Deserialize, Serialize, Clone)]
pub struct UpdateAsset {
    pub name: String,
    pub url: String,
    pub size_bytes: u64,
}

#[derive(Serialize, Clone)]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub page_url: String,
    pub installer: Option<UpdateAsset>,
    pub repo: String,
    pub dismissed: bool,
}

fn config_string(conn: &rusqlite::Connection, key: &str, default: &str) -> String {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| default.to_string())
}

fn config_bool(conn: &rusqlite::Connection, key: &str, default: bool) -> bool {
    db::get_setting(conn, key)
        .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |v: &str| -> Vec<u64> {
        v.trim().trim_start_matches('v').split('.')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().unwrap_or(0))
            .collect()
    };
    let (pa, pb) = (parse(a), parse(b));
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y { return x.cmp(&y); }
    }
    std::cmp::Ordering::Equal
}

fn installer_for(os: &str, arch: &str, assets: &[serde_json::Value]) -> Option<UpdateAsset> {
    let patterns: Vec<&str> = match (os, arch) {
        ("windows", "x86_64") => vec!["x64_en-US.msi", "x64.msi", "win-x64.exe", "x64.exe", ".msi", ".exe"],
        ("windows", "aarch64") => vec!["arm64_en-US.msi", "arm64.msi", "win-arm64.exe", ".msi", ".exe"],
        ("macos", "aarch64") => vec!["aarch64.dmg", "arm64.dmg", ".dmg"],
        ("macos", "x86_64") => vec!["x86_64.dmg", ".dmg"],
        ("linux", "x86_64") => vec!["x86_64.AppImage", ".AppImage", "amd64.deb", ".deb"],
        ("linux", "aarch64") => vec!["aarch64.AppImage", ".AppImage", "arm64.deb", ".deb"],
        _ => vec![".AppImage", ".dmg", ".msi", ".exe"],
    };
    for pat in patterns {
        if let Some(a) = assets.iter().find(|a| {
            a.get("name").and_then(|n| n.as_str()).map(|n| n.to_lowercase().contains(&pat.to_lowercase())).unwrap_or(false)
        }) {
            return Some(UpdateAsset {
                name: a.get("name").and_then(|v| v.as_str()).unwrap_or("installer").to_string(),
                url: a.get("browser_download_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                size_bytes: a.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
            });
        }
    }
    None
}

fn no_update(current: &str, repo: &str, dismissed: bool) -> UpdateInfo {
    UpdateInfo { available: false, current_version: current.into(), latest_version: current.into(),
        release_name: String::new(), release_notes: String::new(), published_at: String::new(),
        page_url: format!("https://github.com/{repo}/releases"), installer: None, repo: repo.into(), dismissed }
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(move || check_updates_blocking(app))
        .await.map_err(|e| format!("update check failed: {e}"))?
}

fn check_updates_blocking(app: AppHandle) -> Result<UpdateInfo, String> {
    let db_state = app.try_state::<Db>().ok_or_else(|| "DB unavailable".to_string())?;
    let (current, repo, auto) = {
        let conn = db::conn(&db_state);
        (app.config().version.clone().unwrap_or_else(|| "0.1.0".into()),
         config_string(&conn, "update_repo", "dropflow-app/dropflow"),
         config_bool(&conn, "auto_update_check", true))
    };
    if !auto {
        let dismissed = db::get_setting(&db::conn(&db_state), "update_dismissed_tag").is_some();
        return Ok(no_update(&current, &repo, dismissed));
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let release: serde_json::Value = net::fetch_json(&url)?;
    let tag = release.get("tag_name").and_then(|v| v.as_str()).unwrap_or("");
    if tag.is_empty() { return Err("GitHub release had no tag".into()); }
    let dismissed_tag = db::get_setting(&db::conn(&db_state), "update_dismissed_tag")
        .and_then(|v| serde_json::from_str::<String>(&v).ok()).unwrap_or_default();
    let dismissed = dismissed_tag == tag;
    if version_cmp(tag, &current) != std::cmp::Ordering::Greater {
        return Ok(no_update(&current, &repo, dismissed));
    }
    let assets = release.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
    let _ = db::set_setting(&db::conn(&db_state), "last_update_check", &db::now());
    Ok(UpdateInfo {
        available: true,
        current_version: current,
        latest_version: tag.to_string(),
        release_name: release.get("name").and_then(|v| v.as_str()).unwrap_or(tag).to_string(),
        release_notes: release.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        published_at: release.get("published_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        page_url: release.get("html_url").and_then(|v| v.as_str()).map(|s| s.to_string())
            .unwrap_or_else(|| format!("https://github.com/{repo}/releases/latest")),
        installer: installer_for(std::env::consts::OS, std::env::consts::ARCH, &assets),
        repo,
        dismissed,
    })
}

#[tauri::command]
pub fn dismiss_update(tag: String, db: State<'_, Db>) -> Result<(), String> {
    db::set_setting(&db::conn(&db), "update_dismissed_tag", &serde_json::to_string(&tag).map_err(|e| e.to_string())?)
}

#[tauri::command]
pub async fn download_update(app: AppHandle, asset: UpdateAsset) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || download_update_blocking(app, asset))
        .await.map_err(|e| format!("update download failed: {e}"))?
}

fn download_update_blocking(app: AppHandle, asset: UpdateAsset) -> Result<String, String> {
    if asset.url.is_empty() { return Err("No installer URL provided".into()); }
    let dir = db::app_data_dir(&app)?.join("updates");
    fs::create_dir_all(&dir).map_err(|e| format!("create updates dir: {e}"))?;
    let safe: String = asset.name.chars().map(|c| if c.is_alphanumeric() || c=='-'||c=='_'||c=='.' { c } else { '_' }).collect();
    let dest = dir.join(safe);
    let mut last_emit = 0u64;
    net::download_to_file(&asset.url, &dest, |done, total| {
        if done.saturating_sub(last_emit) >= 256 * 1024 || total.map(|t| done >= t).unwrap_or(false) {
            last_emit = done;
            let _ = app.emit("update-download-progress", serde_json::json!({"downloaded": done, "total": total}));
        }
    })?;
    Ok(dest.to_string_lossy().to_string())
}

/// Opens the downloaded installer via the OS shell. Never installs silently; the user completes the OS prompt.
#[tauri::command]
pub fn open_installer(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.is_file() { return Err("Downloaded installer not found".into()); }
    tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| format!("open installer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compares_semver() {
        assert_eq!(version_cmp("v0.2.0", "0.1.9"), std::cmp::Ordering::Greater);
        assert_eq!(version_cmp("0.1.0", "0.1.0"), std::cmp::Ordering::Equal);
        assert_eq!(version_cmp("v1.10.0", "v1.9.9"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn selects_platform_installer() {
        let assets = vec![
            serde_json::json!({"name": "DropFlow_0.2.0_x64_en-US.msi", "browser_download_url": "https://example.test/win.msi", "size": 100}),
            serde_json::json!({"name": "DropFlow_0.2.0_aarch64.dmg", "browser_download_url": "https://example.test/mac.dmg", "size": 200}),
            serde_json::json!({"name": "DropFlow_0.2.0_x86_64.AppImage", "browser_download_url": "https://example.test/linux.AppImage", "size": 300}),
        ];
        let win = installer_for("windows", "x86_64", &assets).unwrap();
        assert_eq!(win.name, "DropFlow_0.2.0_x64_en-US.msi");
        assert_eq!(win.size_bytes, 100);
        let mac = installer_for("macos", "aarch64", &assets).unwrap();
        assert_eq!(mac.name, "DropFlow_0.2.0_aarch64.dmg");
        let linux = installer_for("linux", "x86_64", &assets).unwrap();
        assert_eq!(linux.name, "DropFlow_0.2.0_x86_64.AppImage");
    }
}
