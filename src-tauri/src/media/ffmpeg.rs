use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct FfmpegInfo {
    pub path: String,
    pub version: Option<String>,
    pub ffprobe_path: Option<String>,
}

static MANAGED_BIN: Mutex<Option<PathBuf>> = Mutex::new(None);
static SOURCE_MODE: AtomicU8 = AtomicU8::new(0); // 0=auto, 1=system, 2=managed

/// Finds a `bin` directory inside `root` or up to two levels of subdirectories.
/// Handles both plain `root/bin` and gyan.dev's `root/<release>/ffmpeg-*-essentials_build/bin`.
pub fn find_managed_bin(root: &Path) -> Option<PathBuf> {
    let direct = |p: &Path| p.join("bin").is_dir().then(|| p.join("bin"));
    if let Some(b) = direct(root) { return Some(b); }
    let subdirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p).into_iter().flatten().flatten()
            .map(|e| e.path()).filter(|p| p.is_dir()).collect()
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    for first in subdirs(root) {
        if let Some(b) = direct(&first) { candidates.push(b); }
        for second in subdirs(&first) {
            if let Some(b) = direct(&second) { candidates.push(b); }
        }
    }
    candidates.sort();
    candidates.pop()
}

pub fn configure(data_dir: &Path, mode: &str) {
    let root = data_dir.join("tools").join("ffmpeg");
    let bin = find_managed_bin(&root).unwrap_or_else(|| root.join("bin"));
    if let Ok(mut slot) = MANAGED_BIN.lock() { *slot = Some(bin); }
    SOURCE_MODE.store(match mode { "system" => 1, "managed" => 2, _ => 0 }, Ordering::Relaxed);
}

pub fn managed_bin_dir() -> Option<PathBuf> {
    MANAGED_BIN.lock().ok().and_then(|slot| slot.clone())
}

fn bin_name(bin: &str) -> String {
    if cfg!(windows) && !bin.to_lowercase().ends_with(".exe") { format!("{bin}.exe") } else { bin.to_string() }
}

fn which_in(bin: &str, dir: &Path) -> Option<PathBuf> {
    let cand = dir.join(bin_name(bin));
    if cand.is_file() { Some(cand) } else { None }
}

fn which(bin: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if let Some(cand) = which_in(bin, &dir) { return Some(cand); }
        }
    }
    // Common system install fallbacks
    let candidates = [
        "C:/ffmpeg/bin",
        "C:/Program Files/ffmpeg/bin",
    ];
    for c in candidates {
        if let Some(cand) = which_in(bin, Path::new(c)) { return Some(cand); }
    }
    None
}

fn locate_bin(bin: &str) -> Option<PathBuf> {
    let mode = SOURCE_MODE.load(Ordering::Relaxed);
    if mode != 1 {
        if let Some(dir) = managed_bin_dir() {
            if let Some(cand) = which_in(bin, &dir) { return Some(cand); }
        }
    }
    if mode != 2 { which(bin) } else { None }
}

pub fn locate_ffmpeg() -> Option<FfmpegInfo> {
    let path = locate_bin("ffmpeg")?;
    let version = version_line(&path);
    let ffprobe_path = locate_bin("ffprobe").map(|p| p.to_string_lossy().to_string());
    Some(FfmpegInfo { path: path.to_string_lossy().to_string(), version, ffprobe_path })
}

pub fn version_line(path: &Path) -> Option<String> {
    let out = Command::new(path).arg("-version").output().ok()?;
    if !out.status.success() { return None; }
    String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_string())
}

pub fn probe_duration_ms(media_path: &Path) -> Option<i64> {
    let ffprobe = locate_bin("ffprobe")?;
    let out = Command::new(ffprobe)
        .args(["-v","error","-show_entries","format=duration","-of","default=noprint_wrappers=1:nokey=1"])
        .arg(media_path)
        .output().ok()?;
    if !out.status.success() { return None; }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let secs: f64 = s.parse().ok()?;
    Some((secs * 1000.0).round() as i64)
}

#[derive(Debug, Clone)]
pub struct AudioVariantSpec {
    pub input: PathBuf,
    pub output: PathBuf,
    /// Playback speed multiplier (0.25..=1.5). Output duration scales by 1/speed_ratio.
    pub speed_ratio: f64,
    /// When true, only tempo changes (`atempo`); when false, pitch scales by `speed_ratio` too.
    pub preserve_pitch: bool,
}

/// Splits a tempo factor into chained `atempo` stages, each within atempo's supported 0.5..=2.0 range.
fn atempo_chain(ratio: f64) -> String {
    let mut remaining = ratio;
    let mut stages = Vec::new();
    while remaining < 0.5 {
        stages.push("atempo=0.5".to_string());
        remaining /= 0.5;
    }
    while remaining > 2.0 {
        stages.push("atempo=2".to_string());
        remaining /= 2.0;
    }
    stages.push(format!("atempo={remaining}"));
    stages.join(",")
}

pub fn build_audio_variant_args(spec: &AudioVariantSpec) -> Result<Vec<String>, String> {
    if !spec.speed_ratio.is_finite() || !(0.25..=1.5).contains(&spec.speed_ratio) {
        return Err("speed_ratio out of range (expected 0.25..=1.5)".into());
    }
    let filter = if spec.preserve_pitch {
        atempo_chain(spec.speed_ratio)
    } else {
        // Coupled speed + pitch (varispeed, like a tape machine):
        // 1. Normalize to 44100 Hz so asetrate's ratio math is independent of the source sample rate
        //    (e.g. a 48 kHz source must still drop 440 Hz by 0.7 to 308 Hz and stretch duration by 1/0.7).
        // 2. Re-tag samples at 44100*ratio Hz -> pitch becomes ratio*f and duration becomes D/ratio.
        // 3. Resample back to standard 44100 Hz so MP3/AAC/WAV encoders receive a standard rate.
        format!("aresample=44100,asetrate=44100*{r},aresample=44100", r = spec.speed_ratio)
    };
    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), spec.input.to_string_lossy().to_string(), "-vn".into(), "-filter:a".into(), filter];
    // output format inferred by extension; prefer high quality
    let ext = spec.output.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "mp3" => { args.extend(["-c:a".into(),"libmp3lame".into(),"-q:a".into(),"2".into()]); }
        "wav" => { args.extend(["-c:a".into(),"pcm_s16le".into()]); }
        "flac" => { args.extend(["-c:a".into(),"flac".into()]); }
        "m4a" | "aac" => { args.extend(["-c:a".into(),"aac".into(),"-b:a".into(),"192k".into()]); }
        "ogg" => { args.extend(["-c:a".into(),"libvorbis".into(),"-q:a".into(),"5".into()]); }
        _ => { args.extend(["-c:a".into(),"aac".into(),"-b:a".into(),"192k".into()]); }
    }
    args.push(spec.output.to_string_lossy().to_string());
    Ok(args)
}

pub fn run_ffmpeg(ffmpeg: &Path, args: &[String]) -> Result<(), String> {
    let out = Command::new(ffmpeg).args(args).output().map_err(|e| format!("failed to run ffmpeg: {e}"))?;
    if out.status.success() { return Ok(()); }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let tail: String = stderr.lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
    Err(format!("ffmpeg failed (exit {:?}): {}", out.status.code(), tail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn builds_preserve_pitch_args() {
        let spec = AudioVariantSpec { input: PathBuf::from("in.mp3"), output: PathBuf::from("out.mp3"), speed_ratio: 0.85, preserve_pitch: true };
        let args = build_audio_variant_args(&spec).unwrap();
        assert!(args.contains(&"atempo=0.85".to_string()));
        assert!(args.iter().any(|a| a == "libmp3lame"));
    }
    #[test]
    fn builds_coupled_speed_and_pitch_args() {
        // Slowed and sped-up presets pass preserve_pitch=false: pitch must shift along with tempo.
        let spec = AudioVariantSpec { input: PathBuf::from("in.wav"), output: PathBuf::from("out.wav"), speed_ratio: 0.7, preserve_pitch: false };
        let args = build_audio_variant_args(&spec).unwrap();
        let filter = args.iter().find(|a| a.contains("asetrate")).unwrap();
        assert!(filter.contains("asetrate=44100*0.7"));
        assert!(filter.contains("aresample=44100"));
        assert_ne!(filter, "atempo=0.7", "must not fall back to pitch-preserving atempo alone");

        let fast = AudioVariantSpec { input: PathBuf::from("in.wav"), output: PathBuf::from("out.wav"), speed_ratio: 1.2, preserve_pitch: false };
        let fast_args = build_audio_variant_args(&fast).unwrap();
        assert!(fast_args.iter().any(|a| a.contains("asetrate=44100*1.2")));
    }

    #[test]
    fn chains_atempo_for_extreme_pitch_preserving_ratios() {
        assert_eq!(atempo_chain(0.85), "atempo=0.85");
        // 0.25 -> 0.5 * 0.5
        let chained = atempo_chain(0.25);
        assert!(chained.contains("atempo=0.5"), "got {chained}");
        assert!(!chained.contains("atempo=0.25"), "each stage must be >=0.5: {chained}");
    }

    #[test]
    fn rejects_bad_ratio() {
        for bad in [0.0, -0.5, 0.1, 3.0, f64::NAN, f64::INFINITY] {
            let spec = AudioVariantSpec { input: PathBuf::from("in.mp3"), output: PathBuf::from("out.mp3"), speed_ratio: bad, preserve_pitch: false };
            assert!(build_audio_variant_args(&spec).is_err(), "expected {bad} to be rejected");
        }
    }

    /// Decodes audio from any media file to mono 16 kHz s16le and estimates (duration_secs, dominant_hz).
    #[cfg(test)]
    fn measure_audio(ffmpeg: &Path, path: &Path) -> (f64, f64) {
        let out = Command::new(ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"])
            .output()
            .expect("decode audio for measurement");
        assert!(out.status.success(), "decode failed: {}", String::from_utf8_lossy(&out.stderr));
        let samples: Vec<i16> = out.stdout.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        let sr = 16000.0;
        let dur = samples.len() as f64 / sr;
        let start = ((sr * 0.3) as usize).min(samples.len() / 4);
        let end = samples.len().saturating_sub((sr * 0.3) as usize).max(start + 1).min(samples.len());
        let seg = &samples[start..end];
        let mut crossings = 0usize;
        for w in seg.windows(2) {
            if (w[0] < 0 && w[1] >= 0) || (w[0] >= 0 && w[1] < 0) { crossings += 1; }
        }
        let freq = crossings as f64 * sr / (2.0 * seg.len().max(1) as f64);
        (dur, freq)
    }

    /// Real FFmpeg verification of Bug 3: slowed/sped-up variants shift pitch with speed,
    /// and an exported MP4 carries the shifted pitch and expected timing.
    #[test]
    fn smoke_real_ffmpeg_variant_pitch_and_export() {
        if std::env::var("DROPFLOW_FFMPEG_SMOKE").is_err() { return; }
        let ff_info = locate_ffmpeg().expect("FFmpeg not found");
        let ff = PathBuf::from(&ff_info.path);
        let dir = std::env::temp_dir().join(format!("dropflow-smoke-variants-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Test 44.1 kHz and 48 kHz sources so sample-rate-independent pitch scaling is proven.
        for src_rate in [44100, 48000] {
            let src = dir.join(format!("tone-{src_rate}.wav"));
            run_ffmpeg(&ff, &["-y".into(), "-f".into(), "lavfi".into(), "-i".into(),
                format!("sine=frequency=440:sample_rate={src_rate}:duration=4"),
                "-c:a".into(), "pcm_s16le".into(), src.to_string_lossy().to_string()]).unwrap();

            for (ratio, expected_hz, preserve) in [
                (0.85f64, 374.0f64, false),
                (0.70f64, 308.0f64, false),
                (1.20f64, 528.0f64, false),
                (0.85f64, 440.0f64, true), // explicit pitch-preserving mode still keeps 440 Hz
            ] {
                let out = dir.join(format!("v-{src_rate}-{ratio}-{preserve}.wav"));
                let spec = AudioVariantSpec { input: src.clone(), output: out.clone(), speed_ratio: ratio, preserve_pitch: preserve };
                let args = build_audio_variant_args(&spec).unwrap();
                run_ffmpeg(&ff, &args).unwrap();
                let (dur, hz) = measure_audio(&ff, &out);
                let expected_dur = 4.0 / ratio;
                assert!((dur - expected_dur).abs() < expected_dur * 0.04,
                    "sr={src_rate} ratio={ratio} preserve={preserve}: duration {dur} != {expected_dur}");
                assert!((hz - expected_hz).abs() < expected_hz * 0.04,
                    "sr={src_rate} ratio={ratio} preserve={preserve}: pitch {hz} Hz != {expected_hz} Hz");

                if !preserve && src_rate == 44100 && (ratio - 0.7).abs() < 1e-6 {
                    // Render a real MP4 using this variant and verify the exported video's audio pitch & duration.
                    let mp4 = dir.join("exported-slowed.mp4");
                    let req = crate::commands::render::RenderRequest {
                        project_id: "smoke".into(), audio_path: out.to_string_lossy().to_string(),
                        footage_path: None, srt_path: None, output_name: "smoke".into(), start_ms: 0,
                        duration_ms: 5800, width: 360, height: 640, fps: 24, with_subtitles: false,
                        lyrics_text: None, lyric_lines: None, subtitle_style_json: None,
                        timeline_segments: None, encoder: Some("cpu".into()), quality: Some("draft".into()),
                    };
                    let render_args = crate::commands::render::build_render_args_with(&req, &mp4, None, "cpu", "draft");
                    run_ffmpeg(&ff, &render_args).unwrap();
                    let (vdur, vhz) = measure_audio(&ff, &mp4);
                    assert!((vhz - 308.0).abs() < 15.0, "exported video pitch {vhz} Hz should be ~308 Hz, not 440 Hz");
                    assert!(vdur > 5.0 && vdur < 6.2, "exported video duration {vdur}s unexpected");
                }
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_managed_bin_in_nested_release_layout() {
        let root = std::env::temp_dir().join(format!("dropflow-ffmpeg-layout-{}", std::process::id()));
        let nested = root.join("release-20260101").join("ffmpeg-9.1-essentials_build").join("bin");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_managed_bin(&root), Some(nested.clone()));
        let direct = root.join("bin");
        fs::create_dir_all(&direct).unwrap();
        assert_eq!(find_managed_bin(&root), Some(direct));
        fs::remove_dir_all(&root).unwrap();
    }
}
