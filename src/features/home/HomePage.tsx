import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { open } from "@tauri-apps/plugin-dialog";
import { useAppStore } from "../../lib/store";
import { api, type AppInfo } from "../../lib/api";
import { t } from "../../i18n";

export function HomePage() {
  const projects = useAppStore((s) => s.projects);
  const system = useAppStore((s) => s.system);
  const refreshSystem = useAppStore((s) => s.refreshSystem);
  const nav = useNavigate();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [artist, setArtist] = useState("");
  const [busy, setBusy] = useState(false);
  const [showSetup, setShowSetup] = useState(false);
  const refresh = useAppStore((s) => s.refreshProjects);
  const [pkgMsg, setPkgMsg] = useState<string | null>(null); 

  useEffect(() => { api.getAppInfo().then(setInfo).catch(() => {}); }, []);
  useEffect(() => { if (system && !system.onboarding_complete) setShowSetup(true); }, [system]);

  async function create() {
    if (!name.trim() || busy) return;
    setBusy(true);
    try {
      const p = await api.createProject({ name: name.trim(), artistName: artist.trim() || undefined });
      setCreating(false); setName(""); setArtist("");
      await refresh();
      nav(`/projects/${p.id}`);
    } finally { setBusy(false); }
  }

  async function finishSetup() {
    await api.completeOnboarding().catch(() => {});
    await refreshSystem();
    setShowSetup(false);
  }

  return (
    <div className="stack" style={{ gap: 24 }}>
      <div className="card card-pad" style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 24 }}>
        <div style={{ maxWidth: 620 }}>
          <p className="eyebrow" style={{ marginBottom: 8 }}>Workspace</p>
          <h2 style={{ margin: 0, fontSize: 30, fontWeight: 700, letterSpacing: "-0.02em" }}>{t("home.welcome")}</h2>
          <p style={{ margin: "10px 0 0", fontSize: 15, color: "var(--text-muted)", lineHeight: 1.6 }}>{t("home.subtitle")}</p>
          {pkgMsg && <p className="small muted" style={{ marginTop: 10 }}>{pkgMsg}</p>}
          <div className="row" style={{ marginTop: 20 }}>
            <button className="btn btn-primary" onClick={() => setCreating(true)}>{t("home.newProject")}</button>
            <button className="btn btn-secondary" onClick={() => nav("/projects")}>Open projects</button>
            <button className="btn btn-secondary" onClick={async ()=>{ try { const sel = await open({ multiple:false, filters:[{name:'DropFlow Package', extensions:['dropflow','zip']}]}); if(!sel || typeof sel!=='string') return; const res = await api.importProjectPackage(sel); setPkgMsg('Imported project: ' + res.name); await refresh(); nav('/projects/' + res.project_id);} catch(e){ setPkgMsg(String(e)); } }}>Import .dropflow</button>
          </div>
        </div>
        <div style={{ textAlign: "right" }} className="muted small">
          <div>{info?.os ?? ""} {info?.arch ?? ""}</div>
          <div style={{ marginTop: 4 }}>DropFlow {info?.version ?? "..."}</div>
        </div>
      </div>

      <div className="grid-2">
        <div className="card">
          <div className="card-pad card-header" style={{ marginBottom: 0, paddingBottom: 8 }}>
            <div>
              <h3 className="card-title">{t("home.recentProjects")}</h3>
              <p className="card-sub">{t("home.recentProjectsSub")}</p>
            </div>
          </div>
          {projects.length === 0 ? (
            <div style={{ padding: "0 20px 20px" }}>
              <div className="empty">
                <p className="empty-title">{t("home.noProjects")}</p>
                <p>{t("home.noProjectsSub")}</p>
                <button className="btn btn-primary btn-sm" onClick={() => setCreating(true)}>{t("home.newProject")}</button>
              </div>
            </div>
          ) : (
            <div className="list">
              {projects.slice(0, 6).map((p) => (
                <div key={p.id} className="list-row clickable" onClick={() => nav(`/projects/${p.id}`)} role="button" tabIndex={0} onKeyDown={(e)=>e.key==="Enter"&&nav(`/projects/${p.id}`)}>
                  <div style={{ width: 36, height: 36, borderRadius: 9, background: "var(--accent-soft)", color: "var(--accent)", display: "grid", placeItems: "center", fontWeight: 700, fontSize: 14, flex: "0 0 36px" }}>
                    {(p.name || "?").slice(0,1).toUpperCase()}
                  </div>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <p className="list-title" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{p.name}</p>
                    <p className="list-sub">{p.artist_name || "No artist"} · {p.audio_count} audio · {p.video_count} videos</p>
                  </div>
                  <span className="muted small">{new Date(p.updated_at).toLocaleDateString()}</span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="card card-pad">
          <div className="card-header">
            <div>
              <h3 className="card-title">{t("home.status")}</h3>
              <p className="card-sub">{t("home.statusSub")}</p>
            </div>
            <button className="btn btn-ghost btn-sm" onClick={() => void refreshSystem()}>Refresh</button>
          </div>
          <div className="stack" style={{ gap: 0 }}>
            <StatusRow
              label="FFmpeg"
              value={system ? (system.ffmpeg_found ? "Found" : "Not found") : "Checking..."}
              state={system?.ffmpeg_found ? "ok" : "warn"}
              note={system?.ffmpeg_version ?? "Install FFmpeg or let DropFlow manage it (manager coming in rendering milestone). Required for rendering/variants."}
            />
            <StatusRow
              label="FFprobe"
              value={system ? (system.ffprobe_found ? "Found" : "Not found") : "Checking..."}
              state={system?.ffprobe_found ? "ok" : "warn"}
              note="Used to read audio/video duration and metadata."
            />
            <StatusRow label="Transcription model" value="Not installed" state="warn" note="Local Whisper model download/management ships in the lyrics milestone." />
            <StatusRow label="Pixabay" value="Not configured" state="neutral" note="Optional. Add your own API key in Settings (secure storage, never logged)." />
            <StatusRow label="Storage" value={system?.data_dir ? "Ready" : "—"} state="ok" note={system?.data_dir ?? info?.data_dir ?? "Local app data folder."} />
          </div>
        </div>
      </div>

      {creating && (
        <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && setCreating(false)}>
          <div className="modal">
            <h2 className="modal-title">New project</h2>
            <p className="modal-sub">A project holds one song, its lyrics, footage, hooks, and generated videos.</p>
            <div className="stack">
              <div className="field">
                <label className="label" htmlFor="pname">Project name *</label>
                <input id="pname" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="My new single" autoFocus onKeyDown={(e)=>e.key==="Enter"&&create()} />
              </div>
              <div className="field">
                <label className="label" htmlFor="partist">Artist name</label>
                <input id="partist" className="input" value={artist} onChange={(e) => setArtist(e.target.value)} placeholder="Artist" />
              </div>
            </div>
            <div className="modal-actions">
              <button className="btn btn-secondary" onClick={() => setCreating(false)}>Cancel</button>
              <button className="btn btn-primary" onClick={create} disabled={!name.trim() || busy}>{busy ? "Creating..." : "Create project"}</button>
            </div>
          </div>
        </div>
      )}

      {showSetup && (
        <div className="modal-backdrop">
          <div className="modal" style={{ width: "min(680px, calc(100vw - 48px))" }}>
            <p className="eyebrow" style={{ marginBottom: 8 }}>Welcome to DropFlow</p>
            <h2 className="modal-title" style={{ fontSize: 28 }}>Set up your workspace</h2>
            <p className="modal-sub">DropFlow runs locally on your machine. Here’s what it found. You can keep going now and finish setup later in Settings.</p>
            <div className="stack" style={{ gap: 0 }}>
              <StatusRow label="Operating system" value={`${info?.os ?? "unknown"} ${info?.arch ?? ""}`} state="ok" note="Desktop app (Tauri). Windows/macOS/Linux builds supported by project config." />
              <StatusRow label="FFmpeg" value={system?.ffmpeg_found ? "Found" : "Not found"} state={system?.ffmpeg_found ? "ok" : "warn"} note={system?.ffmpeg_version ?? "Needed for video rendering and audio variants. DropFlow will include a managed FFmpeg setup in the rendering milestone; you can also install FFmpeg system-wide."} />
              <StatusRow label="FFprobe" value={system?.ffprobe_found ? "Found" : "Not found"} state={system?.ffprobe_found ? "ok" : "warn"} note="Used to read media duration/metadata." />
              <StatusRow label="Local data folder" value="Ready" state="ok" note={system?.data_dir ?? "Where projects, database, models, and cache are stored."} />
              <StatusRow label="Pixabay (optional)" value="Not configured" state="neutral" note="Add your own API key later to search stock footage. No key is required to use DropFlow." />
              <StatusRow label="Transcription model (optional)" value="Not installed" state="neutral" note="Download a local Whisper model later for automatic lyric transcription." />
            </div>
            <div className="notice" style={{ marginTop: 16 }}>
              <strong style={{ color: "var(--text)" }}>Note:</strong> some features (rendering, transcription, Pixabay) depend on tools/models you install or download. The app will tell you clearly when something is missing and never fake a result.
            </div>
            <div className="modal-actions">
              <button className="btn btn-secondary" onClick={() => setShowSetup(false)}>Remind me later</button>
              <button className="btn btn-primary" onClick={finishSetup}>Continue</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function StatusRow({ label, value, state, note }: { label: string; value: string; state: "ok"|"warn"|"neutral"; note: string }) {
  const color = state === "ok" ? "var(--ok)" : state === "warn" ? "var(--warn)" : "var(--text-faint)";
  return (
    <div style={{ display: "flex", gap: 12, padding: "12px 0", borderBottom: "1px solid var(--border)" }}>
      <span style={{ width: 8, height: 8, borderRadius: 99, background: color, marginTop: 6, flex: "0 0 8px" }} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <div className="row" style={{ justifyContent: "space-between" }}>
          <span style={{ fontSize: 13, fontWeight: 600 }}>{label}</span>
          <span className="small muted" style={{ textAlign: "right", maxWidth: 340 }}>{value}</span>
        </div>
        <p className="small muted" style={{ margin: "3px 0 0" }}>{note}</p>
      </div>
    </div>
  );
}







