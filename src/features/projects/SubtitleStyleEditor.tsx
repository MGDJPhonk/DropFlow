import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, type SubtitleStyle, type SubtitleStyleRecord } from "../../lib/api";

export function SubtitleStyleEditor({ style, onChange }: { style: SubtitleStyle; onChange: (s: SubtitleStyle) => void }) {
  const [presets, setPresets] = useState<SubtitleStyleRecord[]>([]);
  const [fonts, setFonts] = useState<string[]>([]);
  const [sample, setSample] = useState("Feeling like a summer night");
  const [preview, setPreview] = useState<string | null>(null);
  const [previewErr, setPreviewErr] = useState<string | null>(null);
  const [presetName, setPresetName] = useState("");
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const reqSeq = useRef(0);

  useEffect(() => {
    void Promise.all([api.listSubtitleStyles(), api.listSystemFonts()])
      .then(([p, f]) => { setPresets(p); setFonts(f); })
      .catch((e) => setPreviewErr(String(e)));
  }, []);

  useEffect(() => {
    let cancelled = false;
    const seq = ++reqSeq.current;
    const id = window.setTimeout(() => {
      void api.renderSubtitlePreview({ config: style, sampleText: sample, width: 360, height: 640 })
        .then((path) => {
          // Only apply if this is still the newest request and effect hasn't been torn down.
          if (!cancelled && seq === reqSeq.current) { setPreview(path); setPreviewErr(null); }
        })
        .catch((e) => { if (!cancelled && seq === reqSeq.current) setPreviewErr(String(e)); });
    }, 350);
    return () => { cancelled = true; window.clearTimeout(id); };
  }, [style, sample]);

  function patch(partial: Partial<SubtitleStyle>) { onChange({ ...style, ...partial }); }

  async function activate() {
    setBusy(true);
    try { await api.setActiveSubtitleStyle(style); setNotice("Active subtitle style saved."); }
    catch (e) { setPreviewErr(String(e)); }
    finally { setBusy(false); }
  }

  async function savePreset() {
    if (!presetName.trim()) return;
    setBusy(true);
    try {
      await api.saveSubtitleStyle({ name: presetName.trim(), config: style });
      setPresets(await api.listSubtitleStyles());
      setPresetName("");
      setNotice("Preset saved.");
    } catch (e) { setPreviewErr(String(e)); }
    finally { setBusy(false); }
  }

  async function removePreset(id: string) {
    try { await api.deleteSubtitleStyle(id); setPresets(await api.listSubtitleStyles()); }
    catch (e) { setPreviewErr(String(e)); }
  }

  return (
    <div className="stack" style={{ gap: 14 }}>
      {previewErr && <div className="notice notice-danger">{previewErr}</div>}
      {notice && <div className="notice">{notice}</div>}
      <div className="row" style={{ flexWrap: "wrap", gap: 8 }}>
        <span className="small muted">Presets:</span>
        {presets.map((p) => (
          <span key={p.id} className="row" style={{ gap: 4 }}>
            <button className="btn btn-secondary btn-sm" onClick={() => { onChange(p.config); void api.setActiveSubtitleStyle(p.config).catch(() => {}); }}>{p.name}</button>
            {!p.is_default && <button className="btn btn-ghost btn-sm btn-danger" title="Delete preset" onClick={() => void removePreset(p.id)}>×</button>}
          </span>
        ))}
      </div>
      <div className="grid-2" style={{ alignItems: "start" }}>
        <div className="stack" style={{ gap: 12 }}>
          <div className="field">
            <label className="label">Font</label>
            <input className="input" list="df-fonts" value={style.font_name} onChange={(e) => patch({ font_name: e.target.value })} />
            <datalist id="df-fonts">{fonts.map((f) => <option key={f} value={f} />)}</datalist>
          </div>
          <div className="grid-2" style={{ gap: 10 }}>
            <div className="field"><label className="label">Font size</label><input className="input" type="number" min={12} max={160} value={style.font_size} onChange={(e) => patch({ font_size: Number(e.target.value) || 48 })} /></div>
            <div className="field"><label className="label">Alignment (1–9)</label><select className="select" value={style.alignment} onChange={(e) => patch({ alignment: Number(e.target.value) })}>
              <option value={1}>Bottom left</option><option value={2}>Bottom center</option><option value={3}>Bottom right</option>
              <option value={4}>Middle left</option><option value={5}>Middle center</option><option value={6}>Middle right</option>
              <option value={7}>Top left</option><option value={8}>Top center</option><option value={9}>Top right</option>
            </select></div>
            <div className="field"><label className="label">Primary color</label><div className="row"><input type="color" value={style.primary_color} onChange={(e) => patch({ primary_color: e.target.value })} /><input className="input" value={style.primary_color} onChange={(e) => patch({ primary_color: e.target.value })} /></div></div>
            <div className="field"><label className="label">Outline color</label><div className="row"><input type="color" value={style.outline_color} onChange={(e) => patch({ outline_color: e.target.value })} /><input className="input" value={style.outline_color} onChange={(e) => patch({ outline_color: e.target.value })} /></div></div>
            <div className="field"><label className="label">Shadow color</label><div className="row"><input type="color" value={style.back_color} onChange={(e) => patch({ back_color: e.target.value })} /><input className="input" value={style.back_color} onChange={(e) => patch({ back_color: e.target.value })} /></div></div>
            <div className="field"><label className="label">Outline size</label><input className="input" type="number" min={0} max={20} value={style.outline} onChange={(e) => patch({ outline: Number(e.target.value) || 0 })} /></div>
            <div className="field"><label className="label">Shadow</label><input className="input" type="number" min={0} max={20} value={style.shadow} onChange={(e) => patch({ shadow: Number(e.target.value) || 0 })} /></div>
            <div className="field"><label className="label">Bottom margin (px)</label><input className="input" type="number" min={0} max={600} value={style.margin_v} onChange={(e) => patch({ margin_v: Number(e.target.value) || 0 })} /></div>
            <div className="field"><label className="label">Border style</label><select className="select" value={style.border_style} onChange={(e) => patch({ border_style: Number(e.target.value) })}>
              <option value={1}>Outline + shadow</option><option value={3}>Opaque box</option>
            </select></div>
          </div>
          <div className="row" style={{ flexWrap: "wrap", gap: 16 }}>
            <label className="row small"><input type="checkbox" checked={style.bold} onChange={(e) => patch({ bold: e.target.checked })} /> Bold</label>
            <label className="row small"><input type="checkbox" checked={style.italic} onChange={(e) => patch({ italic: e.target.checked })} /> Italic</label>
            <label className="row small"><input type="checkbox" checked={style.karaoke} onChange={(e) => patch({ karaoke: e.target.checked })} /> Karaoke highlight</label>
          </div>
          {style.karaoke && (
            <div className="field"><label className="label">Karaoke highlight color</label><div className="row"><input type="color" value={style.karaoke_color} onChange={(e) => patch({ karaoke_color: e.target.value })} /><input className="input" value={style.karaoke_color} onChange={(e) => patch({ karaoke_color: e.target.value })} /></div></div>
          )}
          <div className="field"><label className="label">Preview text</label><input className="input" value={sample} onChange={(e) => setSample(e.target.value)} /></div>
        </div>
        <div className="stack" style={{ gap: 10, alignItems: "center" }}>
          <div style={{ width: 216, aspectRatio: "9/16", borderRadius: 12, overflow: "hidden", border: "1px solid var(--border)", background: "#14141c" }}>
            {preview ? <img key={preview} src={convertFileSrc(preview)} alt="Subtitle preview" style={{ width: "100%", height: "100%", objectFit: "cover" }} /> : <div style={{ padding: 20, color: "#aaa", fontSize: 12 }}>Rendering preview…</div>}
          </div>
          <p className="small muted" style={{ margin: 0, textAlign: "center" }}>{style.karaoke ? "Mid-line FFmpeg + libass frame so highlight color is visible." : "Real FFmpeg + libass frame, rendered with your exact style."}</p>
        </div>
      </div>
      <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-end", gap: 8, borderTop: "1px solid var(--border)", paddingTop: 12 }}>
        <input className="input" style={{ width: 200 }} placeholder="Preset name" value={presetName} onChange={(e) => setPresetName(e.target.value)} />
        <button className="btn btn-secondary btn-sm" onClick={() => void savePreset()} disabled={busy || !presetName.trim()}>Save as preset</button>
        <button className="btn btn-primary btn-sm" onClick={() => void activate()} disabled={busy}>Use for renders</button>
      </div>
    </div>
  );
}
