import { useMemo, useState } from "react";
import { api, type AudioSource, type FootageItem, type RenderRequest, type SubtitleStyle, type TimelineSegment, type TimedLyricLine } from "../../lib/api";

const RESOLUTIONS: Record<string, [number, number]> = {
  "1080x1920 (9:16)": [1080, 1920],
  "720x1280 (9:16)": [720, 1280],
  "1080x1080 (1:1)": [1080, 1080],
  "1920x1080 (16:9)": [1920, 1080],
};

export function BatchWizard({
  projectId, projectName, audio, footage, style, lyricsLines, lyricsText,
  useTimeline, timelineSegments, onEnqueued,
}: {
  projectId: string;
  projectName: string;
  audio: AudioSource[];
  footage: FootageItem[];
  style: SubtitleStyle;
  lyricsLines: TimedLyricLine[];
  lyricsText: string;
  useTimeline: boolean;
  timelineSegments: TimelineSegment[];
  onEnqueued: () => Promise<void>;
}) {
  const [count, setCount] = useState(Math.min(4, Math.max(1, audio.length || 1)));
  const [selectedAudio, setSelectedAudio] = useState<string[]>(() => audio.slice(0, 4).map((a) => a.id));
  const [selectedFootage, setSelectedFootage] = useState<string[]>([]);
  const [resolution, setResolution] = useState("1080x1920 (9:16)");
  const [fps, setFps] = useState(30);
  const [encoder, setEncoder] = useState("auto");
  const [quality, setQuality] = useState("high");
  const [startSec, setStartSec] = useState(0);
  const [durationSec, setDurationSec] = useState(20);
  const [withSubtitles, setWithSubtitles] = useState(lyricsLines.length > 0);
  const [prefix, setPrefix] = useState(projectName || "Promo");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [doneMsg, setDoneMsg] = useState<string | null>(null);

  const activeAudio = useMemo(() => {
    const chosen = audio.filter((a) => selectedAudio.includes(a.id));
    return chosen.length ? chosen : audio;
  }, [audio, selectedAudio]);
  const activeFootage = useMemo(() => footage.filter((f) => selectedFootage.includes(f.id)), [footage, selectedFootage]);
  const [width, height] = RESOLUTIONS[resolution] ?? [1080, 1920];
  const timelineMs = timelineSegments.reduce((acc, s) => acc + s.duration_ms, 0);
  const effectiveDurationMs = Math.max(Math.round(durationSec * 1000), useTimeline ? timelineMs : 0);

  const variants = useMemo<RenderRequest[]>(() => {
    if (!activeAudio.length) return [];
    const timed = lyricsLines.filter((l) => l.text.trim());
    const styleJson = JSON.stringify(style);
    return Array.from({ length: Math.min(50, Math.max(1, count)) }, (_, i) => {
      const a = activeAudio[i % activeAudio.length];
      const f = activeFootage.length ? activeFootage[i % activeFootage.length] : null;
      const fname = f ? f.file_path.split(/[/\\]/).pop() : "color";
      return {
        project_id: projectId,
        audio_path: a.file_path,
        footage_path: f?.file_path ?? null,
        srt_path: null,
        output_name: `${prefix || "Promo"} ${String(i + 1).padStart(2, "0")} — ${a.label}${fname !== "color" ? ` · ${fname}` : ""}`,
        start_ms: Math.round(startSec * 1000),
        duration_ms: Math.min(Math.max(effectiveDurationMs, 500), a.duration_ms && a.duration_ms > 0 ? a.duration_ms : effectiveDurationMs),
        width, height, fps,
        with_subtitles: withSubtitles && (timed.length > 0 || lyricsText.trim().length > 0),
        lyric_lines: withSubtitles && timed.length ? timed : null,
        lyrics_text: withSubtitles && !timed.length ? lyricsText : null,
        subtitle_style_json: styleJson,
        timeline_segments: useTimeline && timelineSegments.length ? timelineSegments : null,
        encoder: encoder === "auto" ? null : encoder,
        quality,
      };
    });
  }, [activeAudio, activeFootage, count, prefix, startSec, effectiveDurationMs, width, height, fps, withSubtitles, lyricsLines, lyricsText, style, useTimeline, timelineSegments, encoder, quality, projectId]);

  function toggle(list: string[], set: (v: string[]) => void, id: string) {
    set(list.includes(id) ? list.filter((x) => x !== id) : [...list, id]);
  }

  async function enqueue() {
    if (!variants.length) { setErr("Import an audio track first."); return; }
    setBusy(true); setErr(null); setDoneMsg(null);
    try {
      const jobs = await api.enqueueRenderBatch(projectId, variants);
      setDoneMsg(`Queued ${jobs.length} real FFmpeg renders. Track progress below; renders resume automatically if the app restarts.`);
      await onEnqueued();
    } catch (e) { setErr(String(e)); }
    finally { setBusy(false); }
  }

  return (
    <div className="stack" style={{ gap: 14 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      {doneMsg && <div className="notice">{doneMsg}</div>}
      <div className="grid-3">
        <div className="field"><label className="label">Variants (1–50)</label><input className="input" type="number" min={1} max={50} value={count} onChange={(e) => setCount(Math.min(50, Math.max(1, Number(e.target.value) || 1)))} /></div>
        <div className="field"><label className="label">Resolution</label><select className="select" value={resolution} onChange={(e) => setResolution(e.target.value)}>{Object.keys(RESOLUTIONS).map((r) => <option key={r}>{r}</option>)}</select></div>
        <div className="field"><label className="label">Frame rate</label><select className="select" value={fps} onChange={(e) => setFps(Number(e.target.value))}><option value={24}>24 FPS</option><option value={30}>30 FPS</option><option value={60}>60 FPS</option></select></div>
        <div className="field"><label className="label">Encoder</label><select className="select" value={encoder} onChange={(e) => setEncoder(e.target.value)}><option value="auto">Auto (hardware + CPU fallback)</option><option value="cpu">CPU (libx264)</option><option value="nvenc">NVIDIA NVENC</option><option value="qsv">Intel Quick Sync</option><option value="amf">AMD AMF</option><option value="videotoolbox">VideoToolbox</option></select></div>
        <div className="field"><label className="label">Quality</label><select className="select" value={quality} onChange={(e) => setQuality(e.target.value)}><option value="draft">Draft</option><option value="standard">Standard</option><option value="high">High</option><option value="max">Maximum</option></select></div>
        <div className="field"><label className="label">Output name prefix</label><input className="input" value={prefix} onChange={(e) => setPrefix(e.target.value)} /></div>
        <div className="field"><label className="label">Audio start (s)</label><input className="input" type="number" min={0} step={0.5} value={startSec} onChange={(e) => setStartSec(Math.max(0, Number(e.target.value) || 0))} /></div>
        <div className="field"><label className="label">Clip duration (s)</label><input className="input" type="number" min={0.5} max={3600} step={0.5} value={durationSec} onChange={(e) => setDurationSec(Math.max(0.5, Number(e.target.value) || 1))} /></div>
        <div className="field" style={{ justifyContent: "flex-end" }}><label className="row small"><input type="checkbox" checked={withSubtitles} onChange={(e) => setWithSubtitles(e.target.checked)} /> Burn styled/karaoke subtitles</label></div>
      </div>

      <div className="grid-2">
        <div>
          <p className="label">Audio sources (cycled across variants)</p>
          {audio.length === 0 ? <p className="small muted">No audio imported.</p> : (
            <div className="stack" style={{ gap: 6 }}>
              {audio.map((a) => (
                <label key={a.id} className="row small"><input type="checkbox" checked={selectedAudio.includes(a.id)} onChange={() => toggle(selectedAudio, setSelectedAudio, a.id)} /> {a.label} <span className="muted">({a.role})</span></label>
              ))}
            </div>
          )}
        </div>
        <div>
          <p className="label">Footage backgrounds (cycled; none = color)</p>
          {footage.length === 0 ? <p className="small muted">No footage imported — renders will use a clean color background or your timeline.</p> : (
            <div className="stack" style={{ gap: 6 }}>
              {footage.map((f) => (
                <label key={f.id} className="row small"><input type="checkbox" checked={selectedFootage.includes(f.id)} onChange={() => toggle(selectedFootage, setSelectedFootage, f.id)} /> {f.file_path.split(/[/\\]/).pop()}</label>
              ))}
            </div>
          )}
        </div>
      </div>

      {useTimeline && timelineSegments.length > 0 && (
        <div className="notice">Timeline active: {timelineSegments.length} clips ({(timelineMs / 1000).toFixed(1)}s). Duration is extended to cover the full timeline.</div>
      )}

      <div style={{ borderTop: "1px solid var(--border)", paddingTop: 12 }}>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
          <p className="small muted" style={{ margin: 0 }}>Preview: {variants.length} variants · {width}×{height} · {fps}fps · {withSubtitles ? `subtitles (${style.karaoke ? "karaoke" : "styled"})` : "no subtitles"}</p>
          <button className="btn btn-primary btn-sm" onClick={() => void enqueue()} disabled={busy || !variants.length}>{busy ? "Queueing..." : `Queue ${variants.length} renders`}</button>
        </div>
        <div style={{ maxHeight: 200, overflow: "auto", border: "1px solid var(--border)", borderRadius: 10 }}>
          <div className="list">
            {variants.slice(0, 15).map((v, i) => (
              <div key={i} className="list-row" style={{ padding: "8px 12px" }}>
                <span className="pill">{i + 1}</span>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{v.output_name}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>{(v.duration_ms / 1000).toFixed(1)}s · {v.timeline_segments ? "timeline" : (v.footage_path ? "footage" : "color")}{v.with_subtitles ? " · subtitles" : ""}</p>
                </div>
              </div>
            ))}
          </div>
          {variants.length > 15 && <p className="small muted" style={{ margin: 8, textAlign: "center" }}>…and {variants.length - 15} more</p>}
        </div>
      </div>
    </div>
  );
}
