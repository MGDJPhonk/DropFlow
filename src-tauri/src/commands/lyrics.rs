use serde::{Deserialize, Serialize};
use tauri::State;
use crate::db::{self, Db};

#[derive(Serialize, Deserialize, Clone)]
pub struct LyricLine {
    pub id: String,
    pub lyrics_id: String,
    pub line_index: i64,
    pub text: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

#[derive(Serialize)]
pub struct LyricsDoc {
    pub id: String,
    pub project_id: String,
    pub audio_source_id: Option<String>,
    pub source: String,
    pub raw_text: String,
    pub lines: Vec<LyricLine>,
}

fn parse_srt(content: &str) -> Vec<(Option<i64>, Option<i64>, String)> {
    // Minimal SRT parser: index / timecode / text blocks.
    let normalized = content.replace("\r\n", "\n");
    let blocks: Vec<&str> = normalized.split("\n\n").filter(|b| !b.trim().is_empty()).collect();
    let mut out = Vec::new();
    for block in blocks {
        let lines: Vec<&str> = block.lines().collect();
        if lines.is_empty() { continue; }
        let mut i = 0;
        // skip numeric index
        if lines[i].trim().chars().all(|c| c.is_ascii_digit()) { i += 1; }
        if i >= lines.len() { continue; }
        let (start, end) = parse_timecode_line(lines[i]).unwrap_or((None, None));
        if parse_timecode_line(lines[i]).is_some() { i += 1; }
        let text = lines[i..].join("\n").trim().to_string();
        if !text.is_empty() || start.is_some() || end.is_some() {
            out.push((start, end, text));
        }
    }
    out
}

fn parse_timecode_line(line: &str) -> Option<(Option<i64>, Option<i64>)> {
    let parts: Vec<&str> = line.split("-->").collect();
    if parts.len() != 2 { return None; }
    Some((parse_tc(parts[0].trim()), parse_tc(parts[1].trim())))
}
fn parse_tc(s: &str) -> Option<i64> {
    // 00:00:01,234 or 00:00:01.234
    let s = s.replace(',', ".").trim().to_string();
    let bits: Vec<&str> = s.split(':').collect();
    if bits.len() != 3 { return None; }
    let h: i64 = bits[0].parse().ok()?;
    let m: i64 = bits[1].parse().ok()?;
    let sec_parts: Vec<&str> = bits[2].split('.').collect();
    let sec: i64 = sec_parts[0].parse().ok()?;
    let ms: i64 = if sec_parts.len() > 1 {
        let frac = sec_parts[1];
        let padded = format!("{:0<3}", &frac[..frac.len().min(3)]);
        padded.parse().ok()?
    } else { 0 };
    Some(((h * 3600 + m * 60 + sec) * 1000) + ms)
}
fn fmt_tc(ms: i64) -> String {
    let ms = ms.max(0);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let mil = ms % 1000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, mil)
}

#[tauri::command]
pub fn get_lyrics(project_id: String, db: State<'_, Db>) -> Result<Option<LyricsDoc>, String> {
    let conn = db::conn(&db);
    let row = conn.query_row(
        "SELECT id, project_id, audio_source_id, source, raw_text FROM lyrics WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 1",
        rusqlite::params![project_id],
        |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?, r.get::<_,Option<String>>(2)?, r.get::<_,String>(3)?, r.get::<_,String>(4)?))
    ).ok();
    let Some((id, project_id, audio_source_id, source, raw_text)) = row else { return Ok(None); };
    let mut stmt = conn.prepare("SELECT id, lyrics_id, line_index, text, start_ms, end_ms FROM lyric_lines WHERE lyrics_id=?1 ORDER BY line_index ASC").map_err(|e| e.to_string())?;
    let lines = stmt.query_map(rusqlite::params![id], |r| Ok(LyricLine {
        id: r.get(0)?, lyrics_id: r.get(1)?, line_index: r.get(2)?, text: r.get(3)?, start_ms: r.get(4)?, end_ms: r.get(5)?,
    })).map_err(|e| e.to_string())?.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    Ok(Some(LyricsDoc { id, project_id, audio_source_id, source, raw_text, lines }))
}

#[tauri::command]
pub fn save_lyrics(project_id: String, audio_source_id: Option<String>, source: String, raw_text: String, lines: Vec<LyricLineInput>, db: State<'_, Db>) -> Result<LyricsDoc, String> {
    let conn = db::conn(&db);
    let now = db::now();
    let existing_id: Option<String> = conn.query_row("SELECT id FROM lyrics WHERE project_id=?1 ORDER BY updated_at DESC LIMIT 1", rusqlite::params![project_id], |r| r.get(0)).ok();
    let lyrics_id = existing_id.unwrap_or_else(db::new_id);
    conn.execute(
        "INSERT INTO lyrics(id,project_id,audio_source_id,source,raw_text,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)
         ON CONFLICT(id) DO UPDATE SET audio_source_id=excluded.audio_source_id, source=excluded.source, raw_text=excluded.raw_text, updated_at=excluded.updated_at",
        rusqlite::params![lyrics_id, project_id, audio_source_id, source, raw_text, now],
    ).map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM lyric_lines WHERE lyrics_id=?1", rusqlite::params![lyrics_id]).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (i, line) in lines.into_iter().enumerate() {
        let id = db::new_id();
        let line_index = i as i64;
        conn.execute("INSERT INTO lyric_lines(id,lyrics_id,line_index,text,start_ms,end_ms,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            rusqlite::params![id, lyrics_id, line_index, line.text, line.start_ms, line.end_ms, now]).map_err(|e| e.to_string())?;
        out.push(LyricLine { id, lyrics_id: lyrics_id.clone(), line_index, text: line.text, start_ms: line.start_ms, end_ms: line.end_ms });
    }
    conn.execute("UPDATE projects SET updated_at=?1 WHERE id=?2", rusqlite::params![db::now(), project_id]).map_err(|e| e.to_string())?;
    Ok(LyricsDoc { id: lyrics_id, project_id, audio_source_id, source, raw_text, lines: out })
}

#[derive(Deserialize)]
pub struct LyricLineInput { pub text: String, pub start_ms: Option<i64>, pub end_ms: Option<i64> }

#[tauri::command]
pub fn import_srt(project_id: String, srt_content: String, db: State<'_, Db>) -> Result<LyricsDoc, String> {
    let items = parse_srt(&srt_content);
    if items.is_empty() { return Err("No subtitle blocks found in SRT".into()); }
    let raw_text = items.iter().map(|(_,_,t)| t.clone()).collect::<Vec<_>>().join("\n");
    let lines: Vec<LyricLineInput> = items.into_iter().map(|(s,e,t)| LyricLineInput { text: t, start_ms: s, end_ms: e }).collect();
    save_lyrics(project_id, None, "srt".into(), raw_text, lines, db)
}

#[tauri::command]
pub fn export_srt(project_id: String, db: State<'_, Db>) -> Result<String, String> {
    let doc = get_lyrics(project_id, db)?.ok_or("No lyrics found for this project")?;
    let mut out = String::new();
    for (i, line) in doc.lines.iter().enumerate() {
        let start = line.start_ms.unwrap_or(0);
        let end = line.end_ms.unwrap_or(start + 2000);
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, fmt_tc(start), fmt_tc(end), line.text));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_basic_srt() {
        let s = "1\n00:00:01,000 --> 00:00:02,500\nHello world\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond line\n";
        let items = parse_srt(s);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, Some(1000));
        assert_eq!(items[0].2, "Hello world");
    }
    #[test]
    fn formats_timecode() {
        assert_eq!(fmt_tc(61001), "00:01:01,001");
    }
}
