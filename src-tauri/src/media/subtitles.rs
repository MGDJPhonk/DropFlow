use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleStyle {
    #[serde(default = "default_font")]
    pub font_name: String,
    #[serde(default = "default_size")]
    pub font_size: i64,
    #[serde(default = "default_primary")]
    pub primary_color: String,
    #[serde(default = "default_outline")]
    pub outline_color: String,
    #[serde(default = "default_back")]
    pub back_color: String,
    #[serde(default = "default_outline_w")]
    pub outline: i64,
    #[serde(default)]
    pub shadow: i64,
    #[serde(default = "default_alignment")]
    pub alignment: i64,
    #[serde(default = "default_margin_v")]
    pub margin_v: i64,
    #[serde(default = "default_bold")]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_border_style")]
    pub border_style: i64,
    #[serde(default)]
    pub karaoke: bool,
    #[serde(default = "default_karaoke_color")]
    pub karaoke_color: String,
}

fn default_font() -> String { "Arial".into() }
fn default_size() -> i64 { 54 }
fn default_primary() -> String { "#FFFFFF".into() }
fn default_outline() -> String { "#111111".into() }
fn default_back() -> String { "#000000".into() }
fn default_outline_w() -> i64 { 3 }
fn default_alignment() -> i64 { 2 }
fn default_margin_v() -> i64 { 120 }
fn default_bold() -> bool { true }
fn default_border_style() -> i64 { 1 }
fn default_karaoke_color() -> String { "#7C8CFF".into() }

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            font_name: default_font(), font_size: default_size(),
            primary_color: default_primary(), outline_color: default_outline(), back_color: default_back(),
            outline: default_outline_w(), shadow: 0, alignment: default_alignment(),
            margin_v: default_margin_v(), bold: default_bold(), italic: false,
            border_style: default_border_style(), karaoke: false, karaoke_color: default_karaoke_color(),
        }
    }
}

impl SubtitleStyle {
    pub fn from_setting(raw: Option<&str>) -> Self {
        match raw {
            Some(s) => serde_json::from_str(s).unwrap_or_default(),
            None => Self::default(),
        }
    }

    /// ASS colour in &HAABBGGRR format (alpha 00 = opaque).
    pub fn ass_color(hex: &str, alpha: u8) -> String {
        let h = hex.trim().trim_start_matches('#');
        let (r, g, b) = if h.len() == 6 {
            (u8::from_str_radix(&h[0..2], 16).unwrap_or(255),
             u8::from_str_radix(&h[2..4], 16).unwrap_or(255),
             u8::from_str_radix(&h[4..6], 16).unwrap_or(255))
        } else { (255, 255, 255) };
        format!("&H{:02X}{:02X}{:02X}{:02X}", alpha, b, g, r)
    }

    /// FFmpeg `subtitles` filter force_style option (comma-separated `Key=Value`).
    pub fn force_style(&self) -> String {
        let fields = [
            format!("FontName={}", self.font_name.replace(',', "")),
            format!("FontSize={}", self.font_size),
            format!("PrimaryColour={}", Self::ass_color(&self.primary_color, 0)),
            format!("OutlineColour={}", Self::ass_color(&self.outline_color, 0)),
            format!("BackColour={}", Self::ass_color(&self.back_color, 128)),
            format!("BorderStyle={}", self.border_style),
            format!("Outline={}", self.outline),
            format!("Shadow={}", self.shadow),
            format!("Alignment={}", self.alignment),
            format!("MarginV={}", self.margin_v),
            format!("Bold={}", if self.bold { -1 } else { 0 }),
            format!("Italic={}", if self.italic { -1 } else { 0 }),
        ];
        fields.join(",")
    }

    pub fn escape_filter_path(path: &Path) -> String {
        // libass on Windows needs forward slashes and escaped drive colon/commas/apostrophes.
        path.to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:")
            .replace(',', "\\,")
            .replace('\'', "\\'")
    }

    pub fn subtitles_filter(path: &Path) -> String {
        format!("subtitles='{}'", Self::escape_filter_path(path))
    }

    pub fn ass_filter(path: &Path) -> String {
        format!("ass='{}'", Self::escape_filter_path(path))
    }

    /// Chooses `ass=` for ASS/karaoke files and `subtitles=` with force_style for SRT.
    pub fn filter_for(path: &Path, style: &SubtitleStyle) -> String {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext.eq_ignore_ascii_case("ass") {
            Self::ass_filter(path)
        } else {
            format!("{}:force_style='{}'", Self::subtitles_filter(path), style.force_style())
        }
    }
}

pub fn ass_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}").replace('\n', "\\N")
}

pub fn ass_time(ms: i64) -> String {
    let ms = ms.max(0);
    let cs = (ms + 5) / 10;
    let h = cs / 360_000;
    let m = (cs % 360_000) / 6_000;
    let s = (cs % 6_000) / 100;
    let c = cs % 100;
    format!("{h}:{m:02}:{s:02}.{c:02}")
}

/// Generates a real ASS subtitle file with optional karaoke syllable highlighting.
#[cfg(test)]
pub fn build_ass(lines: &[(String, i64, i64)], style: &SubtitleStyle) -> String {
    build_ass_for_size(lines, style, 1080, 1920)
}

pub fn build_ass_for_size(lines: &[(String, i64, i64)], style: &SubtitleStyle, width: i64, height: i64) -> String {
    let width = width.max(100);
    let height = height.max(100);
    let scale = (height as f64) / 1920.0;
    let font_name = style.font_name.replace(',', "");
    let font_size = ((style.font_size as f64) * scale).round().max(8.0) as i64;
    let outline = ((style.outline as f64) * scale).round().max(0.0) as i64;
    let shadow = ((style.shadow as f64) * scale).round().max(0.0) as i64;
    let margin_v = ((style.margin_v as f64) * scale).round().max(0.0) as i64;
    let margin_h = (40.0 * scale).round().max(8.0) as i64;
    // In ASS/libass, karaoke `\k` sweeps text from SecondaryColour (base) to PrimaryColour (highlight).
    let primary = if style.karaoke { SubtitleStyle::ass_color(&style.karaoke_color, 0) } else { SubtitleStyle::ass_color(&style.primary_color, 0) };
    let secondary = SubtitleStyle::ass_color(&style.primary_color, 0);
    let outline_color = SubtitleStyle::ass_color(&style.outline_color, 0);
    let back_color = SubtitleStyle::ass_color(&style.back_color, 0);
    let bold = if style.bold { -1 } else { 0 };
    let italic = if style.italic { -1 } else { 0 };
    let border_style = style.border_style;
    let alignment = style.alignment;
    let mut out = String::new();
    out.push_str(&format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n"));
    out.push_str("[V4+ Styles]\n");
    out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    out.push_str(&format!(
        "Style: Default,{font_name},{font_size},{primary},{secondary},{outline_color},{back_color},{bold},{italic},0,0,100,100,0,0,{border_style},{outline},{shadow},{alignment},{margin_h},{margin_h},{margin_v},1\n\n"
    ));
    out.push_str("[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
    for (text, start, end) in lines {
        let start = (*start).max(0);
        let end = (*end).max(start + 200);
        let body = if style.karaoke { karaoke_text(text, end - start) } else { ass_escape(text) };
        out.push_str(&format!("Dialogue: 0,{},{},Default,,0,0,0,,{}\n", ass_time(start), ass_time(end), body));
    }
    out
}

/// Emits ASS `\k` centisecond tags across word boundaries so libass animates the highlight.
pub fn karaoke_text(text: &str, duration_ms: i64) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() { return String::new(); }
    let total_cs = ((duration_ms.max(100) as f64) / 10.0).round() as i64;
    let total_len: usize = words.iter().map(|w| w.chars().count() + 1).sum::<usize>().max(1);
    let mut out = String::new();
    let mut used_cs = 0i64;
    for (i, w) in words.iter().enumerate() {
        let units = w.chars().count() + 1;
        let cs = if i + 1 == words.len() {
            (total_cs - used_cs).max(1)
        } else {
            let c = ((total_cs as f64) * (units as f64) / (total_len as f64)).round() as i64;
            let c = c.max(1).min(total_cs - used_cs - ((words.len() - i - 1) as i64));
            used_cs += c.max(1);
            c.max(1)
        };
        out.push_str(&format!("{{\\k{}}}{}", cs, ass_escape(w)));
        if i + 1 < words.len() { out.push(' '); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ass_color_bgr_order() {
        assert_eq!(SubtitleStyle::ass_color("#112233", 0), "&H00332211");
    }
    #[test]
    fn ass_time_rounds_to_centiseconds() {
        assert_eq!(ass_time(1234), "0:00:01.23");
    }
    #[test]
    fn ass_escapes_control_chars() {
        assert_eq!(ass_escape("a{b}\\c"), "a\\{b\\}\\\\c");
    }
    #[test]
    fn karaoke_tags_cover_duration() {
        let s = karaoke_text("hello bright world", 2000);
        assert!(s.contains("\\k"));
        let sum: i64 = s.split("\\k").skip(1)
            .filter_map(|p| p.split('}').next().and_then(|n| n.parse::<i64>().ok()))
            .sum();
        assert_eq!(sum, 200);
    }
    #[test]
    fn build_ass_contains_dialogue_and_style() {
        let style = SubtitleStyle { karaoke: true, ..Default::default() };
        let ass = build_ass(&[("line one".into(), 0, 1000)], &style);
        assert!(ass.contains("[V4+ Styles]"));
        assert!(ass.contains("Dialogue: 0,0:00:00.00,0:00:01.00"));
        assert!(ass.contains("\\k"));
    }

    fn style_fields(ass: &str) -> Vec<String> {
        ass.lines().find(|l| l.starts_with("Style: ")).unwrap()
            .trim_start_matches("Style: ").split(',').map(|s| s.to_string()).collect()
    }

    #[test]
    fn ass_scales_shadow_with_font_outline_and_margin() {
        let style = SubtitleStyle { font_size: 60, outline: 6, shadow: 12, margin_v: 120, ..Default::default() };
        let full = build_ass_for_size(&[("hello world".into(), 0, 4000)], &style, 1080, 1920);
        let half = build_ass_for_size(&[("hello world".into(), 0, 4000)], &style, 540, 960);
        let f = style_fields(&full);
        let h = style_fields(&half);
        // Field indices per ASS format: 2=Fontsize, 16=Outline, 17=Shadow, 21=MarginV
        assert_eq!(f[2], "60");
        assert_eq!(f[16], "6");
        assert_eq!(f[17], "12", "shadow must be emitted from style.shadow");
        assert_eq!(h[2], "30");
        assert_eq!(h[16], "3");
        assert_eq!(h[17], "6", "shadow must scale by height/1920 just like outline");
        assert_eq!(f[21].parse::<i64>().unwrap(), 120);
        assert_eq!(h[21].parse::<i64>().unwrap(), 60);
    }

    #[test]
    fn karaoke_highlight_uses_karaoke_color_and_base_uses_primary() {
        let k = SubtitleStyle { karaoke: true, primary_color: "#112233".into(), karaoke_color: "#44AA55".into(), ..Default::default() };
        let ass = build_ass(&[("one two three".into(), 0, 3000)], &k);
        let f = style_fields(&ass);
        assert_eq!(f[3], SubtitleStyle::ass_color("#44AA55", 0), "PrimaryColour is the \\k highlight target");
        assert_eq!(f[4], SubtitleStyle::ass_color("#112233", 0), "SecondaryColour is the un-highlighted base colour");

        let plain = SubtitleStyle { karaoke: false, ..k.clone() };
        let pf = style_fields(&build_ass(&[("one two".into(), 0, 1000)], &plain));
        assert_eq!(pf[3], SubtitleStyle::ass_color("#112233", 0));
        assert!(!build_ass(&[("one two".into(), 0, 1000)], &plain).contains("\\k"));
    }

    /// Real FFmpeg/libass smoke: set DROPFLOW_FFMPEG_SMOKE=1 with FFmpeg on PATH.
    #[test]
    fn smoke_real_ffmpeg_ass_preview() {
        if std::env::var("DROPFLOW_FFMPEG_SMOKE").is_err() { return; }
        let ff = crate::media::ffmpeg::locate_ffmpeg().expect("FFmpeg not found");
        let dir = std::env::temp_dir().join("dropflow-smoke-subs");
        std::fs::create_dir_all(&dir).unwrap();
        let ass_path = dir.join("karaoke.ass");
        let png_path = dir.join("preview.png");
        let style = SubtitleStyle { karaoke: true, ..Default::default() };
        let ass = build_ass_for_size(&[("Feeling like a summer night".into(), 0, 4000)], &style, 360, 640);
        std::fs::write(&ass_path, ass).unwrap();
        let vf = format!("scale=360:640,{}", SubtitleStyle::ass_filter(&ass_path));
        let out = std::process::Command::new(&ff.path)
            .args(["-y", "-f", "lavfi", "-i", "color=c=#14141c:s=360x640:d=1:r=1", "-frames:v", "1", "-vf", &vf])
            .arg(&png_path)
            .output().expect("run ffmpeg");
        assert!(out.status.success(), "ffmpeg ass failed: {}", String::from_utf8_lossy(&out.stderr));
        assert!(std::fs::metadata(&png_path).map(|m| m.len() > 500).unwrap_or(false));
    }
}
