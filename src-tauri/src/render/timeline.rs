use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineSegment {
    #[serde(default = "uid")]
    pub id: String,
    #[serde(default = "kind_default")]
    pub kind: String, // "footage" | "color"
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default = "color_default")]
    pub color: String,
    #[serde(default = "duration_default")]
    pub duration_ms: i64,
    #[serde(default)]
    pub start_ms: i64,
    #[serde(default)]
    pub fade_in_ms: i64,
    #[serde(default)]
    pub fade_out_ms: i64,
    #[serde(default = "zoom_default")]
    pub zoom: f64,
    #[serde(default = "effect_default")]
    pub effect: String, // none | blur | grayscale | vintage | vignette
}

fn uid() -> String { crate::db::new_id() }
fn kind_default() -> String { "color".into() }
fn color_default() -> String { "#000000".into() }
fn duration_default() -> i64 { 5000 }
fn zoom_default() -> f64 { 1.0 }
fn effect_default() -> String { "none".into() }

impl Default for TimelineSegment {
    fn default() -> Self {
        Self {
            id: uid(), kind: kind_default(), source_path: None, color: color_default(),
            duration_ms: duration_default(), start_ms: 0, fade_in_ms: 0, fade_out_ms: 0,
            zoom: zoom_default(), effect: effect_default(),
        }
    }
}

pub fn validate_segments(segments: &[TimelineSegment]) -> Result<(), String> {
    if segments.len() > 30 { return Err("A timeline can contain at most 30 clips".into()); }
    for (i, s) in segments.iter().enumerate() {
        if s.duration_ms < 300 || s.duration_ms > 3_600_000 {
            return Err(format!("Clip {} duration must be between 0.3s and 60m", i + 1));
        }
        if s.start_ms < 0 { return Err(format!("Clip {} start offset cannot be negative", i + 1)); }
        if s.kind == "footage" && s.source_path.as_deref().map(|p| !Path::new(p).exists()).unwrap_or(true) {
            return Err(format!("Clip {} source file is missing", i + 1));
        }
        if !(1.0..=2.0).contains(&s.zoom) { return Err(format!("Clip {} zoom must be between 1.0 and 2.0", i + 1)); }
    }
    Ok(())
}

pub fn total_duration_ms(segments: &[TimelineSegment]) -> i64 {
    segments.iter().map(|s| s.duration_ms).sum()
}

/// Builds a full FFmpeg argument list with filter_complex for a multi-clip timeline + audio + subtitles.
pub fn build_timeline_args(
    segments: &[TimelineSegment],
    width: i64,
    height: i64,
    fps: i64,
    audio_path: &Path,
    audio_start_ms: i64,
    duration_ms: i64,
    srt_filter: Option<&str>,
    encoder: &str,
    quality: &str,
    output: &Path,
) -> Result<Vec<String>, String> {
    validate_segments(segments)?;
    if segments.is_empty() { return Err("Timeline has no clips".into()); }
    let mut args: Vec<String> = vec!["-y".into()];
    for seg in segments {
        let dur = (seg.duration_ms.max(300) as f64) / 1000.0;
        let trim_start = (seg.start_ms.max(0) as f64) / 1000.0;
        if seg.kind == "footage" {
            let src = seg.source_path.as_deref().ok_or("Footage segment missing source_path")?;
            args.extend(["-stream_loop".into(), "-1".into(), "-t".into(), format!("{:.3}", dur + trim_start), "-i".into(), src.to_string()]);
        } else {
            let color = if seg.color.starts_with('#') && seg.color.len() == 7 { seg.color.clone() } else { "#000000".into() };
            args.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("color=c={color}:s={width}x{height}:r={fps}:d={:.3}", dur)]);
        }
    }
    let ss = format!("{:.3}", (audio_start_ms.max(0) as f64) / 1000.0);
    let dur = format!("{:.3}", (duration_ms.max(500) as f64) / 1000.0);
    args.extend(["-ss".into(), ss, "-t".into(), dur.clone(), "-i".into(), audio_path.to_string_lossy().to_string()]);

    let mut filters = Vec::new();
    let mut labels = Vec::new();
    for (i, seg) in segments.iter().enumerate() {
        let d = (seg.duration_ms.max(300) as f64) / 1000.0;
        let trim_s = (seg.start_ms.max(0) as f64) / 1000.0;
        let mut chain = format!("[{i}:v]trim=start={trim_s:.3}:duration={d:.3},setpts=PTS-STARTPTS");
        if seg.kind == "footage" {
            let zw = (width as f64 * seg.zoom.clamp(1.0, 2.0)).round() as i64;
            let zh = (height as f64 * seg.zoom.clamp(1.0, 2.0)).round() as i64;
            chain.push_str(&format!(",scale={zw}x{zh}:force_original_aspect_ratio=increase,crop={zw}:{zh},scale={width}:{height}"));
        } else {
            chain.push_str(&format!(",scale={width}:{height}"));
        }
        match seg.effect.as_str() {
            "blur" => chain.push_str(",boxblur=4:1"),
            "grayscale" => chain.push_str(",hue=s=0"),
            "vintage" => chain.push_str(",colorbalance=rs=0.08:gs=0.03:bs=-0.08,eq=contrast=1.08:saturation=0.85"),
            "vignette" => chain.push_str(",vignette=PI/5"),
            _ => {}
        }
        let fi = (seg.fade_in_ms.max(0) as f64) / 1000.0;
        let fo = (seg.fade_out_ms.max(0) as f64) / 1000.0;
        if fi > 0.0 { chain.push_str(&format!(",fade=t=in:st=0:d={:.3}", fi.min(d))); }
        if fo > 0.0 { chain.push_str(&format!(",fade=t=out:st={:.3}:d={:.3}", (d - fo).max(0.0), fo.min(d))); }
        chain.push_str(&format!(",fps={fps},format=yuv420p[v{i}]"));
        filters.push(chain);
        labels.push(format!("[v{i}]"));
    }
    let concat_in = labels.join("");
    filters.push(format!("{concat_in}concat=n={}:v=1:a=0[vcat]", segments.len()));
    let video_label = if let Some(sf) = srt_filter {
        filters.push(format!("[vcat]{sf}[vsub]"));
        "[vsub]".to_string()
    } else { "[vcat]".to_string() };
    args.extend(["-filter_complex".into(), filters.join(";")]);
    args.extend(["-map".into(), video_label, "-map".into(), format!("{}:a:0", segments.len())]);
    let (encoder_args, _preset, _crf) = crate::commands::render::encoder_settings(encoder, quality);
    args.extend(encoder_args);
    args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(), "-shortest".into(), "-t".into(), dur, "-movflags".into(), "+faststart".into()]);
    args.push(output.to_string_lossy().to_string());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_two_clip_timeline() {
        let segs = vec![
            TimelineSegment { kind: "color".into(), color: "#112233".into(), duration_ms: 2000, ..Default::default() },
            TimelineSegment { kind: "color".into(), color: "#445566".into(), duration_ms: 3000, effect: "grayscale".into(), ..Default::default() },
        ];
        let args = build_timeline_args(&segs, 1080, 1920, 30, Path::new("song.mp3"), 0, 5000, None, "cpu", "standard", Path::new("out.mp4")).unwrap();
        let fc = args.iter().find(|a| a.contains("concat=n=2")).unwrap();
        assert!(fc.contains("[v0][v1]concat=n=2:v=1:a=0[vcat]"));
        assert!(args.iter().any(|a| a.contains("hue=s=0")));
        assert_eq!(total_duration_ms(&segs), 5000);
    }
    #[test]
    fn rejects_missing_footage_source() {
        let segs = vec![TimelineSegment { kind: "footage".into(), source_path: Some("missing-file-xyz.mp4".into()), duration_ms: 1000, ..Default::default() }];
        assert!(validate_segments(&segs).is_err());
    }

    /// Real FFmpeg smoke: builds and runs a 2-clip timeline with styled ASS subtitles.
    #[test]
    fn smoke_real_ffmpeg_timeline() {
        if std::env::var("DROPFLOW_FFMPEG_SMOKE").is_err() { return; }
        let ff = crate::media::ffmpeg::locate_ffmpeg().expect("FFmpeg not found");
        let dir = std::env::temp_dir().join("dropflow-smoke-timeline");
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("tone.wav");
        let ass = dir.join("subs.ass");
        let out = dir.join("timeline.mp4");
        let audio_run = std::process::Command::new(&ff.path)
            .args(["-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=4", "-c:a", "pcm_s16le"])
            .arg(&audio).output().expect("generate tone");
        assert!(audio_run.status.success(), "tone failed: {}", String::from_utf8_lossy(&audio_run.stderr));
        let style = crate::media::subtitles::SubtitleStyle { karaoke: true, ..Default::default() };
        std::fs::write(&ass, crate::media::subtitles::build_ass_for_size(
            &[("Feeling like a summer night".into(), 0, 3000)], &style, 360, 640)).unwrap();
        let segs = vec![
            TimelineSegment { kind: "color".into(), color: "#112233".into(), duration_ms: 2000, fade_in_ms: 200, fade_out_ms: 200, ..Default::default() },
            TimelineSegment { kind: "color".into(), color: "#445566".into(), duration_ms: 2000, effect: "grayscale".into(), fade_in_ms: 200, fade_out_ms: 200, zoom: 1.1, ..Default::default() },
        ];
        let args = build_timeline_args(&segs, 360, 640, 24, &audio, 0, 4000,
            Some(&crate::media::subtitles::SubtitleStyle::ass_filter(&ass)), "cpu", "draft", &out).unwrap();
        let run = std::process::Command::new(&ff.path).args(&args).output().expect("run timeline ffmpeg");
        assert!(run.status.success(), "timeline failed: {}", String::from_utf8_lossy(&run.stderr));
        assert!(std::fs::metadata(&out).map(|m| m.len() > 1000).unwrap_or(false));
    }
}
