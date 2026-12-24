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
    pub speed_ratio: f64, // 0.55..1.0
    pub preserve_pitch: bool,
}

pub fn build_audio_variant_args(spec: &AudioVariantSpec) -> Result<Vec<String>, String> {
    if spec.speed_ratio <= 0.0 || spec.speed_ratio > 2.0 { return Err("speed_ratio out of range".into()); }
    let filter = if spec.preserve_pitch {
        // atempo supports 0.5..2.0; for <0.5 chain (not needed for our presets) 
        format!("atempo={}", spec.speed_ratio)
    } else {
        // Change tempo by resampling: asetrate then aresample resets to common rate.
        // For natural pitch drop with slowdown, adjust sample rate.
        // Using asetrate=44100*ratio,aresample=44100,atempo=1.0 keeps duration scaled by ratio? 
        // Simpler: use asetrate+aresample only.
        format!("asetrate=44100*{r},aresample=44100", r = spec.speed_ratio)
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
    fn builds_natural_pitch_args() {
        let spec = AudioVariantSpec { input: PathBuf::from("in.wav"), output: PathBuf::from("out.wav"), speed_ratio: 0.7, preserve_pitch: false };
        let args = build_audio_variant_args(&spec).unwrap();
        let filter = args.iter().find(|a| a.contains("asetrate")).unwrap();
        assert!(filter.contains("0.7"));
    }
    #[test]
    fn rejects_bad_ratio() {
        let spec = AudioVariantSpec { input: PathBuf::from("in.mp3"), output: PathBuf::from("out.mp3"), speed_ratio: 0.0, preserve_pitch: true };
        assert!(build_audio_variant_args(&spec).is_err());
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
