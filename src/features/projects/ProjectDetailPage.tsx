import { useCallback, useEffect, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { listen } from "@tauri-apps/api/event";
import { api, type ProjectDetail, type AudioSource, type Hook, type LyricsDoc, type FootageItem, type GeneratedVideo, type RenderJob, type SubtitleStyle, type TimelineSegment, type WhisperModelInfo } from "../../lib/api";
import { useAppStore } from "../../lib/store";
import { open, save, message } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import { useCtrlSave } from "../../hooks/useCtrlSave";
import { SubtitleStyleEditor } from "./SubtitleStyleEditor";
import { TimelineEditor } from "./TimelineEditor";
import { BatchWizard } from "./BatchWizard";
import { RenderQueuePanel } from "./RenderQueuePanel";
import { RecoveryPanel } from "./RecoveryPanel";

type LyricLineEdit = { text: string; start_ms: number | null; end_ms: number | null };

export function ProjectDetailPage() {
  const { id } = useParams<{ id: string }>();
  const nav = useNavigate();
  const refresh = useAppStore((s) => s.refreshProjects);
  const settings = useAppStore((s) => s.settings);
  const [project, setProject] = useState<ProjectDetail | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [name, setName] = useState("");
  const [artist, setArtist] = useState("");
  const [description, setDescription] = useState("");
  const [audio, setAudio] = useState<AudioSource[]>([]);
  const [hooks, setHooks] = useState<Hook[]>([]);
  const [newHook, setNewHook] = useState("");
  const [busyAudio, setBusyAudio] = useState(false);
  const [lyricsDoc, setLyricsDoc] = useState<LyricsDoc | null>(null);
  const [lyricsText, setLyricsText] = useState("");
  const [lyricsLines, setLyricsLines] = useState<LyricLineEdit[]>([]);
  const [savingLyrics, setSavingLyrics] = useState(false);
  const [footage, setFootage] = useState<FootageItem[]>([]);
  const [videos, setVideos] = useState<GeneratedVideo[]>([]);
  const [jobs, setJobs] = useState<RenderJob[]>([]);
  const [renderMsg, setRenderMsg] = useState<string | null>(null);
  const [style, setStyle] = useState<SubtitleStyle | null>(null);
  const [timelineSegments, setTimelineSegments] = useState<TimelineSegment[]>([]);
  const [useTimeline, setUseTimeline] = useState(false);
  const [whisperModels, setWhisperModels] = useState<WhisperModelInfo[]>([]);
  const [whisperModelId, setWhisperModelId] = useState("tiny");
  const [transcribing, setTranscribing] = useState<string | null>(null);
  const [recoveryKey, setRecoveryKey] = useState(0);

  const loadJobs = useCallback(async (pid: string) => {
    try { setJobs(await api.listRenderJobs(pid)); } catch {}
    try { setVideos(await api.listVideos(pid)); } catch {}
  }, []);

  const load = useCallback(async (pid: string) => {
    const p = await api.getProject(pid);
    setProject(p); setName(p.name); setArtist(p.artist_name ?? ""); setDescription(p.description ?? "");
    setHooks(p.hooks ?? []);
    try { setAudio(await api.listAudioSources(pid)); } catch { setAudio(p.audio_sources ?? []); }
    try {
      const doc = await api.getLyrics(pid);
      setLyricsDoc(doc);
      if (doc) {
        setLyricsText(doc.raw_text || doc.lines.map((l) => l.text).join("\n"));
        setLyricsLines(doc.lines.map((l) => ({ text: l.text, start_ms: l.start_ms, end_ms: l.end_ms })));
      } else { setLyricsText(""); setLyricsLines([]); }
    } catch { /* ignore */ }
    try { setFootage(await api.listFootage(pid)); } catch { setFootage([]); }
    await loadJobs(pid);
  }, [loadJobs]);

  useEffect(() => { if (id) void load(id).catch((e) => setErr(String(e))); }, [id, load]);

  useEffect(() => {
    void api.getActiveSubtitleStyle().then(setStyle).catch(() => {});
    void api.listWhisperModels().then((ms) => {
      setWhisperModels(ms);
      const downloaded = ms.find((m) => m.status === "downloaded");
      if (downloaded) setWhisperModelId(downloaded.id);
    }).catch(() => {});
  }, []);

  useEffect(() => {
    let unsub: (() => void) | undefined;
    void listen<{ phase?: string; progress?: number }>("whisper-transcribe-progress", (ev) => {
      setTranscribing(ev.payload.phase || "working");
    }).then((fn) => { unsub = fn; });
    return () => unsub?.();
  }, []);

  // Debounced local autosave of drafts for crash recovery.
  useEffect(() => {
    if (!id || !project) return;
    const payload = JSON.stringify({ name, artist, description });
    if (payload === JSON.stringify({ name: project.name, artist: project.artist_name ?? "", description: project.description ?? "" })) return;
    const t = window.setTimeout(() => { void api.saveAutosave(id, "project", payload).catch(() => {}); }, 1200);
    return () => window.clearTimeout(t);
  }, [id, project, name, artist, description]);

  useEffect(() => {
    if (!id || !lyricsDoc) return;
    const existing = lyricsDoc.raw_text || lyricsDoc.lines.map((l) => l.text).join("\n");
    if (lyricsText === existing) return;
    const t = window.setTimeout(() => { void api.saveAutosave(id, "lyrics", JSON.stringify({ lyricsText, lyricsLines })).catch(() => {}); }, 1200);
    return () => window.clearTimeout(t);
  }, [id, lyricsDoc, lyricsText, lyricsLines]);

  async function saveProject() {
    if (!id) return;
    setSaving(true); setErr(null);
    try {
      await api.updateProject(id, { name: name.trim() || "Untitled Project", artistName: artist.trim() || null, description: description.trim() || null });
      await api.clearAutosave(id, "project");
      await load(id); await refresh();
    } catch (e) { setErr(String(e)); } finally { setSaving(false); }
  }
  useCtrlSave(() => { void saveProject(); });

  async function remove() {
    if (!id || !confirm("Delete this project? This cannot be undone.")) return;
    await api.deleteProject(id); await refresh(); nav("/projects");
  }

  async function importAudio() {
    if (!id) return;
    const selected = await open({ multiple: false, filters: [{ name: "Audio", extensions: ["mp3","wav","flac","aac","ogg","m4a"] }] });
    if (!selected || typeof selected !== "string") return;
    setBusyAudio(true); setErr(null);
    try { await api.importAudioFile({ projectId: id, sourcePath: selected, copyIntoProject: true }); await load(id); await refresh(); }
    catch (e) { setErr(String(e)); } finally { setBusyAudio(false); }
  }

  async function makeVariant(sourceAudioId: string, preset: "slowed"|"super_slowed"|"ultra_slowed"|"sped_up"|"faster_sped_up") {
    if (!id) return;
    // Slowed and sped-up tracks change pitch together with speed (varispeed, like tape).
    const map = {
      slowed: { label: "Slowed", speedRatio: 0.85, preservePitch: false },
      super_slowed: { label: "Super Slowed", speedRatio: 0.70, preservePitch: false },
      ultra_slowed: { label: "Ultra Slowed", speedRatio: 0.55, preservePitch: false },
      sped_up: { label: "Sped Up", speedRatio: 1.20, preservePitch: false },
      faster_sped_up: { label: "Faster Sped Up", speedRatio: 1.35, preservePitch: false },
    } as const;
    const v = map[preset];
    setBusyAudio(true); setErr(null);
    try { await api.createAudioVariant({ projectId: id, sourceAudioId, label: v.label, speedRatio: v.speedRatio, preservePitch: v.preservePitch }); await load(id); await refresh(); }
    catch (e) { setErr(String(e)); } finally { setBusyAudio(false); }
  }

  async function removeAudio(audioId: string) {
    if (!id || !confirm("Remove this audio file from the project?")) return;
    setBusyAudio(true); setErr(null);
    try { await api.deleteAudioSource(audioId); await load(id); await refresh(); }
    catch (e) { setErr(String(e)); } finally { setBusyAudio(false); }
  }

  async function transcribe(source: AudioSource) {
    if (!id) return;
    setErr(null); setTranscribing("preparing");
    try {
      const doc = await api.transcribeAudio({ projectId: id, audioSourceId: source.id, modelId: whisperModelId, language: settings?.whisper_language ?? "auto" });
      setLyricsDoc(doc);
      setLyricsText(doc.raw_text || doc.lines.map((l) => l.text).join("\n"));
      setLyricsLines(doc.lines.map((l) => ({ text: l.text, start_ms: l.start_ms, end_ms: l.end_ms })));
      await api.clearAutosave(id, "lyrics");
      setRenderMsg("Local Whisper transcription saved as timed lyrics.");
    } catch (e) { setErr(String(e)); } finally { setTranscribing(null); }
  }

  async function addHook() {
    if (!id || !newHook.trim()) return;
    try { await api.addHook(id, newHook.trim()); setNewHook(""); await load(id); }
    catch (e) { setErr(String(e)); }
  }

  async function removeHook(hookId: string) {
    if (!id) return;
    try { await api.deleteHook(hookId); await load(id); } catch (e) { setErr(String(e)); }
  }

  function syncLinesFromText(text: string) {
    setLyricsText(text);
    const lines = text.replace(/\r\n/g, "\n").split("\n");
    setLyricsLines((prev) => lines.map((textLine, i) => ({ text: textLine, start_ms: prev[i]?.start_ms ?? null, end_ms: prev[i]?.end_ms ?? null })));
  }

  async function saveLyrics() {
    if (!id) return;
    setSavingLyrics(true); setErr(null);
    try {
      const doc = await api.saveLyrics({ projectId: id, source: "manual", rawText: lyricsText, lines: lyricsLines });
      setLyricsDoc(doc);
      setLyricsLines(doc.lines.map((l) => ({ text: l.text, start_ms: l.start_ms, end_ms: l.end_ms })));
      await api.clearAutosave(id, "lyrics");
    } catch (e) { setErr(String(e)); } finally { setSavingLyrics(false); }
  }

  async function doImportSrt() {
    if (!id) return;
    const selected = await open({ multiple: false, filters: [{ name: "Subtitles (SRT)", extensions: ["srt"] }] });
    if (!selected || typeof selected !== "string") return;
    setSavingLyrics(true); setErr(null);
    try {
      const doc = await api.importSrtFile(id, selected);
      setLyricsDoc(doc);
      setLyricsText(doc.raw_text || doc.lines.map((l) => l.text).join("\n"));
      setLyricsLines(doc.lines.map((l) => ({ text: l.text, start_ms: l.start_ms, end_ms: l.end_ms })));
    } catch (e) { setErr(String(e)); } finally { setSavingLyrics(false); }
  }

  async function doExportPackage() {
    if (!project) return;
    try {
      const dest = await save({ defaultPath: project.name.replace(/[^a-z0-9-_ ]/gi, "_") + ".dropflow", filters: [{ name: "DropFlow Project", extensions: ["dropflow"] }] });
      if (!dest || typeof dest !== "string") return;
      const res = await api.exportProjectPackage(project.id, dest);
      await message(`Project package exported to:\n${res.path}`, { title: "Exported", kind: "info" });
    } catch (e) { setErr(String(e)); }
  }

  async function doExportSrt() {
    if (!id) return;
    const dest = await save({ defaultPath: (project?.name || "lyrics").replace(/[^a-z0-9-_ ]/gi, "_") + ".srt", filters: [{ name: "Subtitles (SRT)", extensions: ["srt"] }] });
    if (!dest || typeof dest !== "string") return;
    setSavingLyrics(true); setErr(null);
    try { await api.exportSrtFile(id, dest); }
    catch (e) { setErr(String(e)); } finally { setSavingLyrics(false); }
  }

  async function importFootage() {
    if (!id) return;
    const selected = await open({ multiple: false, filters: [{ name: "Video", extensions: ["mp4","mov","webm","mkv","avi"] }] });
    if (!selected || typeof selected !== "string") return;
    try { await api.importFootageFile({ projectId: id, sourcePath: selected, copyIntoProject: true }); setFootage(await api.listFootage(id)); }
    catch (e) { setErr(String(e)); }
  }

  async function restoreAutosave(key: string, value: string) {
    if (!id) return;
    try {
      const parsed = JSON.parse(value);
      if (key === "project") { setName(parsed.name ?? name); setArtist(parsed.artist ?? artist); setDescription(parsed.description ?? description); }
      if (key === "lyrics") { setLyricsText(parsed.lyricsText ?? ""); setLyricsLines(parsed.lyricsLines ?? []); }
      await api.clearAutosave(id, key);
      setRecoveryKey((k) => k + 1);
      setRenderMsg("Draft restored. Save to make it permanent.");
    } catch (e) { setErr(String(e)); }
  }

  const original = audio.find((a) => a.role === "original") ?? audio[0] ?? null;
  const timedLines = lyricsLines
    .filter((l) => l.text.trim())
    .map((l, i, arr) => ({
      text: l.text,
      start_ms: l.start_ms ?? Math.round((i * 10000) / Math.max(1, arr.length)),
      end_ms: l.end_ms ?? Math.round(((i + 1) * 10000) / Math.max(1, arr.length)),
    }));

  if (err) return <div className="notice notice-danger">{err}</div>;
  if (!project) return <div className="muted">Loading project...</div>;

  return (
    <div className="stack" style={{ gap: 20, maxWidth: 1100 }}>
      <div className="row" style={{ justifyContent: "space-between", alignItems: "flex-start" }}>
        <div>
          <p className="eyebrow" style={{ marginBottom: 6 }}>Project</p>
          <h2 style={{ margin: 0, fontSize: 28, fontWeight: 700, letterSpacing: "-0.02em" }}>{project.name}</h2>
          <p className="muted" style={{ margin: "6px 0 0" }}>{project.artist_name || "No artist name"} · {audio.length} audio · {videos.length} renders</p>
        </div>
        <div className="row">
          <button className="btn btn-secondary" onClick={() => void doExportPackage()}>Export project (.dropflow)</button>
          <button className="btn btn-secondary" onClick={() => nav("/projects")}>Back</button>
        </div>
      </div>

      <RecoveryPanel key={recoveryKey} projectId={project.id} onReload={() => load(project.id)} onRestoreAutosave={(k, v) => void restoreAutosave(k, v)} />

      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Project details</h3>
            <p className="card-sub">Changes save locally (Ctrl/Cmd+S supported). Unsaved edits are automatically drafted for recovery.</p>
          </div>
          <div className="row">
            <button className="btn btn-danger" onClick={() => void remove()}>Delete</button>
            <button className="btn btn-primary" onClick={() => void saveProject()} disabled={saving}>{saving ? "Saving..." : "Save"}</button>
          </div>
        </div>
        <div className="grid-2">
          <div className="field"><label className="label" htmlFor="pname">Project name</label><input id="pname" className="input" value={name} onChange={(e) => setName(e.target.value)} /></div>
          <div className="field"><label className="label" htmlFor="partist">Artist name</label><input id="partist" className="input" value={artist} onChange={(e) => setArtist(e.target.value)} /></div>
        </div>
        <div className="field" style={{ marginTop: 14 }}>
          <label className="label" htmlFor="pdesc">Description</label>
          <textarea id="pdesc" className="textarea" value={description} onChange={(e) => setDescription(e.target.value)} placeholder="Notes about this release..." />
        </div>
      </div>

      <div className="grid-2">
        <div className="card card-pad">
          <div className="card-header">
            <div>
              <h3 className="card-title">Audio</h3>
              <p className="card-sub">Import a local file (copied into the project). Real FFmpeg slowed/sped-up variants and local Whisper transcription.</p>
            </div>
            <button className="btn btn-primary btn-sm" onClick={() => void importAudio()} disabled={busyAudio}>{busyAudio ? "Working..." : "Import audio"}</button>
          </div>
          {audio.length === 0 ? (
            <div className="empty"><p className="empty-title">No audio yet</p><p>Import an MP3/WAV/FLAC/M4A file to get started.</p></div>
          ) : (
            <div className="list">
              {audio.map((a) => (
                <div key={a.id} className="list-row" style={{ alignItems: "flex-start" }}>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <p className="list-title" style={{ margin: 0 }}>{a.label}</p>
                    <p className="list-sub" style={{ margin: "2px 0 0" }}>{a.role}{a.duration_ms ? ` · ${formatMs(a.duration_ms)}` : ""}{a.speed_ratio ? ` · ${a.speed_ratio}x` : ""}{a.pitch_preserved === false ? " · pitch shifted" : a.pitch_preserved === true ? " · pitch preserved" : ""}</p>
                    {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
                    <audio id={a.id === original?.id ? "df-audio-preview" : undefined} controls preload="metadata" src={convertFileSrc(a.file_path)} style={{ width: "100%", marginTop: 8, height: 32 }} />
                  </div>
                  <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-end" }}>
                    {a.role === "original" && (
                      <>
                        <button className="btn btn-ghost btn-sm" title="0.85x speed with lower pitch" onClick={() => void makeVariant(a.id, "slowed")} disabled={busyAudio}>Slowed</button>
                        <button className="btn btn-ghost btn-sm" title="0.70x speed with lower pitch" onClick={() => void makeVariant(a.id, "super_slowed")} disabled={busyAudio}>Super</button>
                        <button className="btn btn-ghost btn-sm" title="0.55x speed with lower pitch" onClick={() => void makeVariant(a.id, "ultra_slowed")} disabled={busyAudio}>Ultra</button>
                        <button className="btn btn-ghost btn-sm" title="1.20x speed with higher pitch" onClick={() => void makeVariant(a.id, "sped_up")} disabled={busyAudio}>Sped Up</button>
                        <button className="btn btn-ghost btn-sm" title="1.35x speed with higher pitch" onClick={() => void makeVariant(a.id, "faster_sped_up")} disabled={busyAudio}>Faster</button>
                      </>
                    )}
                    <button className="btn btn-secondary btn-sm" onClick={() => void transcribe(a)} disabled={!!transcribing || !whisperModels.some((m) => m.status === "downloaded")} title={whisperModels.some((m) => m.status === "downloaded") ? "Transcribe locally with Whisper" : "Download a Whisper model in Settings first"}>
                      {transcribing ? `Whisper: ${transcribing}` : "Transcribe"}
                    </button>
                    <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void removeAudio(a.id)} disabled={busyAudio}>Remove</button>
                  </div>
                </div>
              ))}
            </div>
          )}
          <div className="row" style={{ marginTop: 12, justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
            <span className="small muted">Whisper model: {whisperModels.filter((m) => m.status === "downloaded").length ? "ready" : "download in Settings"}</span>
            <select className="select" style={{ width: 180 }} value={whisperModelId} onChange={(e) => setWhisperModelId(e.target.value)}>
              {whisperModels.length === 0 && <option value="tiny">tiny (download in Settings)</option>}
              {whisperModels.map((m) => <option key={m.id} value={m.id} disabled={m.status !== "downloaded"}>{m.display_name}{m.status === "downloaded" ? "" : " (not downloaded)"}</option>)}
            </select>
          </div>
        </div>

        <div className="card card-pad">
          <div className="card-header">
            <div>
              <h3 className="card-title">Hooks</h3>
              <p className="card-sub">Short lines you can reuse for on-screen text and promos.</p>
            </div>
          </div>
          <div className="row" style={{ marginBottom: 12 }}>
            <input className="input" placeholder="Add a hook..." value={newHook} onChange={(e) => setNewHook(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); void addHook(); } }} />
            <button className="btn btn-secondary" onClick={() => void addHook()} disabled={!newHook.trim()}>Add</button>
          </div>
          {hooks.length === 0 ? <p className="small muted">No hooks yet.</p> : (
            <div className="list">
              {hooks.map((h) => (
                <div key={h.id} className="list-row">
                  <span className="small" style={{ flex: 1 }}>{h.text}</span>
                  <button className="btn btn-ghost btn-sm" onClick={() => void removeHook(h.id)}>Remove</button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Lyrics / Subtitles</h3>
            <p className="card-sub">Local Whisper transcription, manual lyrics, SRT import/export, per-line timing, and tap-to-set-start.</p>
          </div>
          <div className="row" style={{ flexWrap: "wrap" }}>
            <button className="btn btn-secondary btn-sm" onClick={() => void doImportSrt()} disabled={savingLyrics}>Import SRT</button>
            <button className="btn btn-secondary btn-sm" onClick={() => void doExportSrt()} disabled={savingLyrics || lyricsLines.length === 0}>Export SRT</button>
            <button className="btn btn-secondary btn-sm" onClick={() => { const a = (document.getElementById("df-audio-preview") as HTMLAudioElement | null); if (!a) return; const tms = Math.round(a.currentTime * 1000); setLyricsLines((lines) => { const idx = lines.findIndex((l) => l.start_ms == null); const i = idx >= 0 ? idx : 0; return lines.map((l, k) => k === i ? { ...l, start_ms: tms, end_ms: l.end_ms ?? (tms + 2000) } : l); }); }} disabled={lyricsLines.length === 0}>Tap set start (preview)</button>
            <button className="btn btn-primary btn-sm" onClick={() => void saveLyrics()} disabled={savingLyrics}>{savingLyrics ? "Saving..." : "Save lyrics"}</button>
          </div>
        </div>
        {renderMsg && <div className="notice" style={{ marginBottom: 12 }}>{renderMsg}</div>}
        <div className="grid-2">
          <div className="field">
            <label className="label" htmlFor="lyrics">Lyrics (one line per caption)</label>
            <textarea id="lyrics" className="textarea" style={{ minHeight: 220 }} value={lyricsText} onChange={(e) => syncLinesFromText(e.target.value)} placeholder={"Paste your lyrics here...\nOne line per caption"} />
            <p className="small muted" style={{ marginTop: 8 }}>{lyricsLines.length} lines · {lyricsDoc ? `saved (${lyricsDoc.source})` : "not saved yet"}</p>
          </div>
          <div>
            <p className="label">Line timing (ms, optional)</p>
            <div style={{ maxHeight: 260, overflow: "auto", border: "1px solid var(--border)", borderRadius: 10, padding: 8, background: "var(--bg-soft)" }}>
              {lyricsLines.length === 0 ? <p className="small muted" style={{ margin: 8 }}>Lines will appear here as you type.</p> :
                lyricsLines.map((l, i) => (
                  <div key={i} style={{ display: "grid", gridTemplateColumns: "1fr 90px 90px", gap: 8, alignItems: "center", padding: "6px 0", borderBottom: "1px solid var(--border)" }}>
                    <span className="small" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{i + 1}. {l.text || <span className="muted">(empty)</span>}</span>
                    <input className="input" style={{ padding: "6px 8px" }} placeholder="start" value={l.start_ms ?? ""} onChange={(e) => { const v = e.target.value === "" ? null : Number(e.target.value); setLyricsLines((prev) => prev.map((x, idx) => idx === i ? { ...x, start_ms: Number.isFinite(v as number) ? (v as number) : null } : x)); }} />
                    <input className="input" style={{ padding: "6px 8px" }} placeholder="end" value={l.end_ms ?? ""} onChange={(e) => { const v = e.target.value === "" ? null : Number(e.target.value); setLyricsLines((prev) => prev.map((x, idx) => idx === i ? { ...x, end_ms: Number.isFinite(v as number) ? (v as number) : null } : x)); }} />
                  </div>
                ))}
            </div>
            <p className="small muted" style={{ marginTop: 8 }}>Tip: play the original audio, then press “Tap set start” to stamp the next untimed line.</p>
          </div>
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-header"><div><h3 className="card-title">Subtitle style &amp; karaoke</h3><p className="card-sub">Styled ASS subtitles rendered by FFmpeg + libass. Preview updates live; karaoke highlights timed lines.</p></div></div>
        {style ? <SubtitleStyleEditor style={style} onChange={setStyle} /> : <p className="small muted">Loading subtitle styles…</p>}
      </div>

      <div className="card card-pad">
        <div className="card-header"><div><h3 className="card-title">Timeline editor</h3><p className="card-sub">Multi-clip visual sequence with fades, zoom, color grades, and effects.</p></div></div>
        <TimelineEditor projectId={project.id} footage={footage} enabled={useTimeline} onEnabledChange={setUseTimeline} onSegmentsChange={setTimelineSegments} />
      </div>

      <div className="grid-2">
        <div className="card card-pad">
          <div className="card-header">
            <div><h3 className="card-title">Footage</h3><p className="card-sub">Import a local clip, or search Pixabay in Footage Library.</p></div>
            <button className="btn btn-secondary btn-sm" onClick={() => void importFootage()}>Import footage</button>
          </div>
          {footage.length === 0 ? (
            <div className="empty"><p className="empty-title">No footage yet</p><p>Import a clip or download from Pixabay. Otherwise renders use a clean color background.</p></div>
          ) : (
            <div className="list">{footage.map((f) => (
              <div key={f.id} className="list-row">
                <div style={{ minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0 }}>{f.file_path.split(/[/\\]/).pop()}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>{f.source}{f.duration_ms ? ` · ${formatMs(f.duration_ms)}` : ""}</p>
                </div>
              </div>
            ))}</div>
          )}
        </div>

        <div className="card card-pad">
          <div className="card-header"><div><h3 className="card-title">Render queue</h3><p className="card-sub">Persistent, resumable FFmpeg jobs with live progress, pause/resume, cancel, and retry.</p></div></div>
          <RenderQueuePanel jobs={jobs} videos={videos} onChanged={() => loadJobs(project.id)} />
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-header"><div><h3 className="card-title">Batch video wizard</h3><p className="card-sub">Mix audio sources, backgrounds, styles, and encoders into up to 50 real promo videos. Jobs survive app restarts.</p></div></div>
        {style && (
          <BatchWizard
            projectId={project.id}
            projectName={project.name}
            audio={audio}
            footage={footage}
            style={style}
            lyricsLines={timedLines}
            lyricsText={lyricsText}
            useTimeline={useTimeline}
            timelineSegments={timelineSegments}
            onEnqueued={() => loadJobs(project.id)}
          />
        )}
      </div>

      <p className="small muted">Created {new Date(project.created_at).toLocaleString()} · Last saved {new Date(project.updated_at).toLocaleString()}</p>
    </div>
  );
}

function formatMs(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}
