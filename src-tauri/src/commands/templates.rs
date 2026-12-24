use serde::Serialize;
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize, Clone)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub config_json: String,
    pub is_builtin: bool,
    pub created_at: String,
}

fn seed_defaults(conn: &rusqlite::Connection) -> Result<(), String> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM templates", [], |r| r.get(0)).unwrap_or(0);
    if count > 0 { return Ok(()); }
    let now = db::now();
    let presets: Vec<(&str,&str,&str,i64)> = vec![
        ("Clean Vertical 9:16", "style", "{\"width\":1080,\"height\":1920,\"fps\":30,\"subtitle\":\"bottom\",\"font\":\"Inter\"}", 1),
        ("Square Promo 1:1", "style", "{\"width\":1080,\"height\":1080,\"fps\":30,\"subtitle\":\"bottom\",\"font\":\"Inter\"}", 1),
        ("Landscape 16:9", "style", "{\"width\":1920,\"height\":1080,\"fps\":30,\"subtitle\":\"bottom\",\"font\":\"Inter\"}", 1),
        ("Slowed Batch (4 variants)", "batch", "{\"variants\":[{\"label\":\"Original\",\"speed\":1.0},{\"label\":\"Slowed\",\"speed\":0.85},{\"label\":\"Super Slowed\",\"speed\":0.7},{\"label\":\"Ultra Slowed\",\"speed\":0.55}],\"max\":50}", 1),
    ];
    for (name, kind, cfg, builtin) in presets {
        conn.execute("INSERT INTO templates(id,name,kind,config_json,is_builtin,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            rusqlite::params![db::new_id(), name, kind, cfg, builtin, now]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn list_templates(db: State<'_, Db>) -> Result<Vec<Template>, String> {
    let conn = db::conn(&db);
    seed_defaults(&conn)?;
    let mut stmt = conn.prepare("SELECT id,name,kind,config_json,is_builtin,created_at FROM templates ORDER BY is_builtin DESC, created_at DESC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(Template {
        id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, config_json: r.get(3)?, is_builtin: r.get::<_,i64>(4)? != 0, created_at: r.get(5)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_template(name: String, kind: String, config_json: String, db: State<'_, Db>) -> Result<Template, String> {
    if name.trim().is_empty() { return Err("Template name is required".into()); }
    let conn = db::conn(&db);
    let now = db::now();
    let id = db::new_id();
    conn.execute("INSERT INTO templates(id,name,kind,config_json,is_builtin,created_at,updated_at) VALUES (?1,?2,?3,?4,0,?5,?5)",
        rusqlite::params![id, name.trim(), kind, config_json, now]).map_err(|e| e.to_string())?;
    Ok(Template { id, name: name.trim().to_string(), kind, config_json, is_builtin: false, created_at: now })
}

#[tauri::command]
pub fn delete_template(id: String, db: State<'_, Db>) -> Result<(), String> {
    let conn = db::conn(&db);
    conn.execute("DELETE FROM templates WHERE id=?1 AND is_builtin=0", rusqlite::params![id]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn export_template_file(id: String, dest_path: String, db: State<'_, Db>) -> Result<String, String> {
    let conn = db::conn(&db);
    let (name, kind, config_json): (String, String, String) = conn.query_row(
        "SELECT name, kind, config_json FROM templates WHERE id=?1", rusqlite::params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    ).map_err(|e| format!("template not found: {e}"))?;
    let payload = serde_json::json!({
        "format": "dropflow-template", "version": 1, "name": name, "kind": kind, "config_json": config_json
    });
    std::fs::write(&dest_path, serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?)
        .map_err(|e| format!("write template file: {e}"))?;
    Ok(dest_path)
}

#[tauri::command]
pub fn import_template_file(path: String, db: State<'_, Db>) -> Result<Template, String> {
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("read template file: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| format!("invalid template JSON: {e}"))?;
    if v.get("format").and_then(|x| x.as_str()) != Some("dropflow-template") {
        return Err("File is not a DropFlow template".into());
    }
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("Imported template").to_string();
    let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("style").to_string();
    let config_json = v.get("config_json").and_then(|x| x.as_str()).unwrap_or("{}").to_string();
    save_template(name, kind, config_json, db)
}
