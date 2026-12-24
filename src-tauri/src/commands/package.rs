use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use tauri::{AppHandle, State};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use crate::db::{self, Db};

#[derive(Serialize)]
pub struct PackageResult { pub path: String }

fn _copy_project_files(src_root: &Path, dest_root: &Path) -> Result<(), String> {
    if !src_root.exists() { return Ok(()); }
    for entry in WalkDir::new(src_root).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let rel = entry.path().strip_prefix(src_root).map_err(|e| e.to_string())?;
            let dest = dest_root.join(rel);
            if let Some(p) = dest.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; }
            fs::copy(entry.path(), &dest).map_err(|e| format!("copy {}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn export_project_package(app: AppHandle, project_id: String, dest_path: String, db: State<'_, Db>) -> Result<PackageResult, String> {
    let conn = db::conn(&db);
    // collect project json
    let project: serde_json::Value = conn.query_row("SELECT id,name,artist_name,description,created_at,updated_at FROM projects WHERE id=?1", rusqlite::params![project_id], |r| {
        Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"artist_name":r.get::<_,Option<String>>(2)?,"description":r.get::<_,Option<String>>(3)?,"created_at":r.get::<_,String>(4)?,"updated_at":r.get::<_,String>(5)?}))
    }).map_err(|_| "Project not found".to_string())?;
    let mut stmt = conn.prepare("SELECT id,role,label,file_path,original_file_path,is_copy,duration_ms,speed_ratio,pitch_preserved,source_audio_id,created_at FROM audio_sources WHERE project_id=?1").map_err(|e| e.to_string())?;
    let audio: Vec<serde_json::Value> = stmt.query_map(rusqlite::params![project_id], |r| Ok(serde_json::json!({
        "id":r.get::<_,String>(0)?,"role":r.get::<_,String>(1)?,"label":r.get::<_,String>(2)?,"file_path":r.get::<_,String>(3)?,"original_file_path":r.get::<_,Option<String>>(4)?,"is_copy":r.get::<_,i64>(5)?!=0,"duration_ms":r.get::<_,Option<i64>>(6)?,"speed_ratio":r.get::<_,Option<f64>>(7)?,"pitch_preserved":r.get::<_,Option<i64>>(8)?,"source_audio_id":r.get::<_,Option<String>>(9)?,"created_at":r.get::<_,String>(10)?
    }))).map_err(|e| e.to_string())?.collect::<Result<_,_>>().map_err(|e| e.to_string())?;
    let hooks: Vec<serde_json::Value> = {
        let mut s = conn.prepare("SELECT id,text,position,created_at FROM hooks WHERE project_id=?1 ORDER BY position ASC").map_err(|e| e.to_string())?;
        s.query_map(rusqlite::params![project_id], |r| Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"text":r.get::<_,String>(1)?,"position":r.get::<_,i64>(2)?,"created_at":r.get::<_,String>(3)?}))).map_err(|e| e.to_string())?.collect::<Result<_,_>>().map_err(|e| e.to_string())?
    };
    let lyrics: Option<serde_json::Value> = conn.query_row("SELECT id,source,raw_text FROM lyrics WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 1", rusqlite::params![project_id], |r| Ok(serde_json::json!({"id":r.get::<_,String>(0)?,"source":r.get::<_,String>(1)?,"raw_text":r.get::<_,String>(2)?}))).ok();
    let manifest = serde_json::json!({"format":"dropflow-project","version":1,"project":project,"audio":audio,"hooks":hooks,"lyrics":lyrics});

    let file = fs::File::create(&dest_path).map_err(|e| format!("create package: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("manifest.json", opts).map_err(|e| e.to_string())?;
    zip.write_all(serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;

    // include project media files
    let project_dir = db::app_data_dir(&app)?.join("projects").join(&project_id);
    if project_dir.exists() {
        for entry in WalkDir::new(&project_dir).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let rel = entry.path().strip_prefix(&project_dir).map_err(|e| e.to_string())?;
                let rel_str = format!("files/{}", rel.to_string_lossy().replace('\\', "/"));
                zip.start_file(rel_str, opts).map_err(|e| e.to_string())?;
                let bytes = fs::read(entry.path()).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
            }
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(PackageResult { path: dest_path })
}

#[tauri::command]
pub fn import_project_package(app: AppHandle, package_path: String, db: State<'_, Db>) -> Result<serde_json::Value, String> {
    let file = fs::File::open(&package_path).map_err(|e| format!("open package: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("invalid package: {e}"))?;
    // read manifest
    let mut manifest_str = String::new();
    {
        let mut mf = archive.by_name("manifest.json").map_err(|_| "Package missing manifest.json".to_string())?;
        mf.read_to_string(&mut manifest_str).map_err(|e| e.to_string())?;
    }
    let manifest: serde_json::Value = serde_json::from_str(&manifest_str).map_err(|e| format!("invalid manifest: {e}"))?;
    if manifest.get("format").and_then(|v| v.as_str()) != Some("dropflow-project") { return Err("Not a DropFlow project package".into()); }
    let proj = manifest.get("project").ok_or("Manifest missing project")?;
    let _old_id = proj.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let name = proj.get("name").and_then(|v| v.as_str()).unwrap_or("Imported Project").to_string();
    let artist = proj.get("artist_name").and_then(|v| v.as_str()).map(|s| s.to_string());
    let desc = proj.get("description").and_then(|v| v.as_str()).map(|s| s.to_string());

    let new_id = db::new_id();
    let now = db::now();
    {
        let conn = db::conn(&db);
        conn.execute("INSERT INTO projects(id,name,artist_name,description,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?5)", rusqlite::params![new_id, name, artist, desc, now]).map_err(|e| e.to_string())?;
    }

    // extract files safely
    let dest_root = db::app_data_dir(&app)?.join("projects").join(&new_id);
    fs::create_dir_all(&dest_root).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_owned()) else { continue; };
        let name = enclosed.to_string_lossy().to_string();
        if !name.starts_with("files/") { continue; }
        let rel = name.trim_start_matches("files/");
        if rel.is_empty() { continue; }
        let out_path = dest_root.join(rel);
        if entry.is_dir() { fs::create_dir_all(&out_path).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = out_path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        fs::write(&out_path, buf).map_err(|e| e.to_string())?;
    }

    // re-map audio/hook/lyrics records to new project + new file paths
    {
        let conn = db::conn(&db);
        if let Some(audio) = manifest.get("audio").and_then(|v| v.as_array()) {
            for a in audio {
                let aid = db::new_id();
                let role = a.get("role").and_then(|v| v.as_str()).unwrap_or("original");
                let label = a.get("label").and_then(|v| v.as_str()).unwrap_or("Audio");
                let old_path = a.get("file_path").and_then(|v| v.as_str()).unwrap_or("");
                let file_name = Path::new(old_path).file_name().and_then(|s| s.to_str()).unwrap_or("audio.bin");
                // try to locate in extracted files (by filename)
                let mut new_path = dest_root.join("audio").join(file_name);
                if !new_path.exists() {
                    // search
                    if let Some(found) = WalkDir::new(&dest_root).into_iter().filter_map(|e| e.ok()).find(|e| e.file_type().is_file() && e.file_name().to_string_lossy() == file_name) {
                        new_path = found.path().to_path_buf();
                    }
                }
                conn.execute("INSERT INTO audio_sources(id,project_id,role,label,file_path,original_file_path,is_copy,duration_ms,sample_rate,channels,speed_ratio,pitch_preserved,source_audio_id,created_at,updated_at)
                    VALUES (?1,?2,?3,?4,?5,NULL,1,?6,NULL,NULL,?7,?8,NULL,?9,?9)",
                    rusqlite::params![aid, new_id, role, label, new_path.to_string_lossy().to_string(), a.get("duration_ms").and_then(|v| v.as_i64()), a.get("speed_ratio").and_then(|v| v.as_f64()), a.get("pitch_preserved").and_then(|v| v.as_bool()).map(|b| if b {1} else {0}), now]).ok();
            }
        }
        if let Some(hooks) = manifest.get("hooks").and_then(|v| v.as_array()) {
            for (i,h) in hooks.iter().enumerate() {
                let text = h.get("text").and_then(|v| v.as_str()).unwrap_or("");
                if text.trim().is_empty() { continue; }
                conn.execute("INSERT INTO hooks(id,project_id,text,position,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
                    rusqlite::params![db::new_id(), new_id, text, i as i64, now]).ok();
            }
        }
        if let Some(ly) = manifest.get("lyrics") {
            let raw = ly.get("raw_text").and_then(|v| v.as_str()).unwrap_or("");
            if !raw.trim().is_empty() {
                let lid = db::new_id();
                conn.execute("INSERT INTO lyrics(id,project_id,audio_source_id,source,raw_text,created_at,updated_at) VALUES (?1,?2,NULL,'imported',?3,?4,?4)", rusqlite::params![lid, new_id, raw, now]).ok();
                for (i,line) in raw.lines().enumerate() {
                    let t = line.trim_end();
                    if t.trim().is_empty() { continue; }
                    conn.execute("INSERT INTO lyric_lines(id,lyrics_id,line_index,text,start_ms,end_ms,created_at,updated_at) VALUES (?1,?2,?3,?4,NULL,NULL,?5,?5)", rusqlite::params![db::new_id(), lid, i as i64, t, now]).ok();
                }
            }
        }
    }

    Ok(serde_json::json!({"project_id": new_id, "imported_from": _old_id, "name": name}))
}


