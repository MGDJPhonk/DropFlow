use rusqlite::{params, Connection};

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial",
        sql: r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    artist_name TEXT,
    description TEXT,
    cover_image_path TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audio_sources (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT 'original',
    label TEXT NOT NULL,
    file_path TEXT NOT NULL,
    original_file_path TEXT,
    is_copy INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER,
    sample_rate INTEGER,
    channels INTEGER,
    speed_ratio REAL,
    pitch_preserved INTEGER,
    source_audio_id TEXT REFERENCES audio_sources(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audio_sources_project ON audio_sources(project_id);

CREATE TABLE IF NOT EXISTS lyrics (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    audio_source_id TEXT REFERENCES audio_sources(id) ON DELETE SET NULL,
    source TEXT NOT NULL DEFAULT 'manual',
    raw_text TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_lyrics_project ON lyrics(project_id);

CREATE TABLE IF NOT EXISTS lyric_lines (
    id TEXT PRIMARY KEY,
    lyrics_id TEXT NOT NULL REFERENCES lyrics(id) ON DELETE CASCADE,
    line_index INTEGER NOT NULL,
    text TEXT NOT NULL DEFAULT '',
    start_ms INTEGER,
    end_ms INTEGER,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_lyric_lines_lyrics ON lyric_lines(lyrics_id, line_index);

CREATE TABLE IF NOT EXISTS hooks (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_hooks_project ON hooks(project_id, position);

CREATE TABLE IF NOT EXISTS footage (
    id TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    source TEXT NOT NULL DEFAULT 'local',
    file_path TEXT NOT NULL,
    original_url TEXT,
    pixabay_id INTEGER,
    duration_ms INTEGER,
    width INTEGER,
    height INTEGER,
    aspect_ratio TEXT,
    category TEXT,
    tags TEXT,
    license_info TEXT,
    attribution TEXT,
    is_shared INTEGER NOT NULL DEFAULT 0,
    favorite INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_footage_project ON footage(project_id);

CREATE TABLE IF NOT EXISTS templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'style',
    config_json TEXT NOT NULL DEFAULT '{}',
    is_builtin INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS generated_videos (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'planned',
    output_path TEXT,
    config_json TEXT NOT NULL DEFAULT '{}',
    duration_ms INTEGER,
    width INTEGER,
    height INTEGER,
    fps INTEGER,
    file_size_bytes INTEGER,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_videos_project ON generated_videos(project_id);

CREATE TABLE IF NOT EXISTS render_jobs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    video_id TEXT REFERENCES generated_videos(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'queued',
    progress REAL NOT NULL DEFAULT 0,
    phase TEXT,
    logs TEXT,
    error_message TEXT,
    started_at TEXT,
    finished_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_jobs_project ON render_jobs(project_id);
CREATE INDEX IF NOT EXISTS idx_jobs_status ON render_jobs(status);

CREATE TABLE IF NOT EXISTS calendar_entries (
    id TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    video_id TEXT REFERENCES generated_videos(id) ON DELETE SET NULL,
    platform TEXT NOT NULL DEFAULT 'tiktok',
    scheduled_at TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    notes TEXT,
    reminder_enabled INTEGER NOT NULL DEFAULT 1,
    reminder_offset_minutes INTEGER NOT NULL DEFAULT 30,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_calendar_scheduled ON calendar_entries(scheduled_at);

CREATE TABLE IF NOT EXISTS notifications (
    id TEXT PRIMARY KEY,
    calendar_entry_id TEXT REFERENCES calendar_entries(id) ON DELETE CASCADE,
    fire_at TEXT NOT NULL,
    fired_at TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    message TEXT NOT NULL,
    created_at TEXT NOT NULL
);
"#,
    },
    Migration {
        version: 2,
        name: "v1_full_pipeline",
        sql: r#"
ALTER TABLE calendar_entries ADD COLUMN title TEXT NOT NULL DEFAULT '';
ALTER TABLE calendar_entries ADD COLUMN reminder_notified_at TEXT;
ALTER TABLE render_jobs ADD COLUMN config_json TEXT;
ALTER TABLE render_jobs ADD COLUMN output_path TEXT;
ALTER TABLE render_jobs ADD COLUMN batch_id TEXT;
ALTER TABLE render_jobs ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS subtitle_styles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    config_json TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS timelines (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    config_json TEXT NOT NULL DEFAULT '{"segments":[]}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS whisper_models (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'available',
    file_path TEXT,
    language TEXT NOT NULL DEFAULT 'multilingual',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS update_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
"#,
    },
];

pub fn run(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL);")
        .map_err(|e| e.to_string())?;
    let current: i64 = conn
        .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
        .unwrap_or(0);
    for m in MIGRATIONS {
        if m.version > current {
            let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(m.sql).map_err(|e| format!("migration {} ({}): {e}", m.version, m.name))?;
            tx.execute(
                "INSERT INTO schema_migrations(version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![m.version, m.name, super::now()],
            ).map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
        }
    }
    super::ensure_default_settings(conn)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().expect("mem db");
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        run(&conn).expect("migrations");
        conn
    }

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let conn = setup();
        run(&conn).expect("second run");
        let version: i64 = conn.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
        assert!(version >= 1);
        let tables: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('projects','audio_sources','lyrics','lyric_lines','hooks','footage','templates','generated_videos','render_jobs','calendar_entries','notifications','settings')",
            [], |r| r.get(0)
        ).unwrap();
        assert_eq!(tables, 12);
    }

    #[test]
    fn default_settings_seeded() {
        let conn = setup();
        let theme: String = conn.query_row("SELECT value FROM settings WHERE key='theme'", [], |r| r.get(0)).unwrap();
        assert_eq!(theme, "\"light\"");
    }

    #[test]
    fn project_crud_round_trip() {
        let conn = setup();
        let id = crate::db::new_id();
        let now = crate::db::now();
        conn.execute("INSERT INTO projects(id,name,artist_name,description,created_at,updated_at) VALUES (?1,?2,?3,NULL,?4,?5)",
            rusqlite::params![id, "Song A", "Artist", now, now]).unwrap();
        let name: String = conn.query_row("SELECT name FROM projects WHERE id=?1", rusqlite::params![id], |r| r.get(0)).unwrap();
        assert_eq!(name, "Song A");
        conn.execute("UPDATE projects SET name='Song B', updated_at=?1 WHERE id=?2", rusqlite::params![crate::db::now(), id]).unwrap();
        let name2: String = conn.query_row("SELECT name FROM projects WHERE id=?1", rusqlite::params![id], |r| r.get(0)).unwrap();
        assert_eq!(name2, "Song B");
        conn.execute("DELETE FROM projects WHERE id=?1", rusqlite::params![id]).unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM projects WHERE id=?1", rusqlite::params![id], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn cascade_delete_removes_children() {
        let conn = setup();
        let pid = crate::db::new_id();
        let now = crate::db::now();
        conn.execute("INSERT INTO projects(id,name,created_at,updated_at) VALUES (?1,'P',?2,?2)", rusqlite::params![pid, now]).unwrap();
        conn.execute("INSERT INTO hooks(id,project_id,text,position,created_at,updated_at) VALUES (?1,?2,'hey',0,?3,?3)",
            rusqlite::params![crate::db::new_id(), pid, now]).unwrap();
        conn.execute("DELETE FROM projects WHERE id=?1", rusqlite::params![pid]).unwrap();
        let hooks: i64 = conn.query_row("SELECT COUNT(*) FROM hooks", [], |r| r.get(0)).unwrap();
        assert_eq!(hooks, 0);
    }
}
