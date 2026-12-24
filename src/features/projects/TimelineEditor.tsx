import { useEffect, useState } from "react";
import { api, type FootageItem, type TimelineSegment } from "../../lib/api";

export function TimelineEditor({
  projectId, footage, enabled, onEnabledChange, onSegmentsChange,
}: {
  projectId: string;
  footage: FootageItem[];
  enabled: boolean;
  onEnabledChange: (v: boolean) => void;
  onSegmentsChange: (segs: TimelineSegment[]) => void;
}) {
  const [segments, setSegments] = useState<TimelineSegment[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setSegments([]);
    void api.getTimeline(projectId).then((doc) => { setSegments(doc.segments); onSegmentsChange(doc.segments); }).catch((e) => setErr(String(e)));
  }, [projectId]);

  const totalMs = segments.reduce((acc, s) => acc + s.duration_ms, 0);

  function update(next: TimelineSegment[]) {
    setSegments(next);
    onSegmentsChange(next);
  }

  function addColor() {
    update([...segments, {
      id: crypto.randomUUID(), kind: "color", source_path: null, color: "#14141c",
      duration_ms: 5000, start_ms: 0, fade_in_ms: 300, fade_out_ms: 300, zoom: 1, effect: "none",
    }]);
  }

  function addFootage(item: FootageItem) {
    update([...segments, {
      id: crypto.randomUUID(), kind: "footage", source_path: item.file_path, color: "#000000",
      duration_ms: Math.min(item.duration_ms || 5000, 15000), start_ms: 0,
      fade_in_ms: 300, fade_out_ms: 300, zoom: 1, effect: "none",
    }]);
  }

  function patch(index: number, partial: Partial<TimelineSegment>) {
    update(segments.map((s, i) => (i === index ? { ...s, ...partial } : s)));
  }

  function move(index: number, delta: number) {
    const target = index + delta;
    if (target < 0 || target >= segments.length) return;
    const next = [...segments];
    [next[index], next[target]] = [next[target], next[index]];
    update(next);
  }

  async function save() {
    setSaving(true); setErr(null); setNotice(null);
    try {
      const doc = await api.saveTimeline(projectId, segments);
      setSegments(doc.segments);
      onSegmentsChange(doc.segments);
      const ms = await api.validateTimeline(doc.segments);
      setNotice(`Timeline saved (${(ms / 1000).toFixed(1)}s).`);
    } catch (e) { setErr(String(e)); }
    finally { setSaving(false); }
  }

  return (
    <div className="stack" style={{ gap: 12 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      {notice && <div className="notice">{notice}</div>}
      <div className="setting-row">
        <div>
          <p className="setting-label">Use multi-clip timeline for renders</p>
          <p className="setting-desc">Render a sequence of color cards and footage clips with fades, zoom, and effects. Total timeline: {(totalMs / 1000).toFixed(1)}s · {segments.length}/30 clips.</p>
        </div>
        <label className="toggle">
          <input type="checkbox" checked={enabled && segments.length > 0} disabled={segments.length === 0} onChange={(e) => onEnabledChange(e.target.checked)} />
          <span className="toggle-track" />
        </label>
      </div>

      {segments.length > 0 && (
        <div style={{ display: "flex", height: 10, borderRadius: 999, overflow: "hidden", border: "1px solid var(--border)", background: "var(--bg-soft)" }}>
          {segments.map((s) => (
            <div key={s.id} style={{ flex: Math.max(1, s.duration_ms), background: s.kind === "color" ? s.color : "var(--accent)", borderRight: "1px solid rgba(255,255,255,0.25)" }} title={`${s.kind} · ${(s.duration_ms / 1000).toFixed(1)}s`} />
          ))}
        </div>
      )}

      <div className="row" style={{ flexWrap: "wrap", gap: 8 }}>
        <button className="btn btn-secondary btn-sm" onClick={addColor} disabled={segments.length >= 30}>+ Color clip</button>
        {footage.length > 0 && (
          <select className="select" style={{ width: 220 }} value="" onChange={(e) => { const item = footage.find((f) => f.id === e.target.value); if (item) addFootage(item); }} disabled={segments.length >= 30}>
            <option value="">+ Add footage clip…</option>
            {footage.map((f) => <option key={f.id} value={f.id}>{f.file_path.split(/[/\\]/).pop()}</option>)}
          </select>
        )}
        <span className="spacer" />
        <button className="btn btn-primary btn-sm" onClick={() => void save()} disabled={saving}>{saving ? "Saving..." : "Save timeline"}</button>
      </div>

      {segments.length === 0 ? <p className="small muted" style={{ margin: 0 }}>Add a clip to build a timeline. Otherwise renders use a single background source.</p> : (
        <div className="stack" style={{ gap: 10 }}>
          {segments.map((s, i) => (
            <div key={s.id} style={{ border: "1px solid var(--border)", borderRadius: 10, padding: 12, background: "var(--bg-soft)" }}>
              <div className="row" style={{ justifyContent: "space-between", marginBottom: 10 }}>
                <div className="row">
                  <span className="pill">{i + 1}</span>
                  <strong className="small">{s.kind === "color" ? "Color card" : (s.source_path?.split(/[/\\]/).pop() || "Footage")}</strong>
                  <span className="small muted">{(s.duration_ms / 1000).toFixed(1)}s</span>
                </div>
                <div className="row">
                  <button className="btn btn-ghost btn-sm" onClick={() => move(i, -1)} disabled={i === 0}>↑</button>
                  <button className="btn btn-ghost btn-sm" onClick={() => move(i, 1)} disabled={i === segments.length - 1}>↓</button>
                  <button className="btn btn-ghost btn-sm btn-danger" onClick={() => update(segments.filter((_, idx) => idx !== i))}>Remove</button>
                </div>
              </div>
              <div className="grid-4" style={{ gap: 8 }}>
                <div className="field"><label className="label">Duration (s)</label><input className="input" type="number" min={0.3} max={3600} step={0.1} value={(s.duration_ms / 1000).toFixed(1)} onChange={(e) => patch(i, { duration_ms: Math.round((Number(e.target.value) || 0.5) * 1000) })} /></div>
                <div className="field"><label className="label">Start offset (s)</label><input className="input" type="number" min={0} step={0.1} value={(s.start_ms / 1000).toFixed(1)} onChange={(e) => patch(i, { start_ms: Math.round(Math.max(0, Number(e.target.value) || 0) * 1000) })} /></div>
                <div className="field"><label className="label">Fade in (s)</label><input className="input" type="number" min={0} step={0.1} value={(s.fade_in_ms / 1000).toFixed(1)} onChange={(e) => patch(i, { fade_in_ms: Math.round(Math.max(0, Number(e.target.value) || 0) * 1000) })} /></div>
                <div className="field"><label className="label">Fade out (s)</label><input className="input" type="number" min={0} step={0.1} value={(s.fade_out_ms / 1000).toFixed(1)} onChange={(e) => patch(i, { fade_out_ms: Math.round(Math.max(0, Number(e.target.value) || 0) * 1000) })} /></div>
                <div className="field"><label className="label">Effect</label><select className="select" value={s.effect} onChange={(e) => patch(i, { effect: e.target.value })}><option value="none">None</option><option value="blur">Blur</option><option value="grayscale">Grayscale</option><option value="vintage">Vintage</option><option value="vignette">Vignette</option></select></div>
                <div className="field"><label className="label">Zoom (1.0–2.0)</label><input className="input" type="number" min={1} max={2} step={0.05} value={s.zoom} onChange={(e) => patch(i, { zoom: Math.min(2, Math.max(1, Number(e.target.value) || 1)) })} /></div>
                {s.kind === "color" && <div className="field"><label className="label">Color</label><div className="row"><input type="color" value={s.color} onChange={(e) => patch(i, { color: e.target.value })} /><input className="input" value={s.color} onChange={(e) => patch(i, { color: e.target.value })} /></div></div>}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
