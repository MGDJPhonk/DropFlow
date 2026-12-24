import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { useAppStore } from "../../lib/store";
import { api } from "../../lib/api";
import { t } from "../../i18n";

export function ProjectsPage() {
  const projects = useAppStore((s) => s.projects);
  const refresh = useAppStore((s) => s.refreshProjects);
  const nav = useNavigate();
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [artist, setArtist] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  async function create() {
    if (!name.trim() || busy) return;
    setBusy(true); setErr(null);
    try {
      const p = await api.createProject({ name: name.trim(), artistName: artist.trim() || undefined });
      setCreating(false); setName(""); setArtist("");
      await refresh();
      nav(`/projects/${p.id}`);
    } catch (e) { setErr(String(e)); } finally { setBusy(false); }
  }

  return (
    <div className="stack" style={{ gap: 20 }}>
      <div className="row" style={{ justifyContent: "space-between", alignItems: "flex-start" }}>
        <div>
          <p className="muted" style={{ margin: 0, fontSize: 14 }}>{t("projects.subtitle")}</p>
        </div>
        <button className="btn btn-primary" onClick={() => setCreating(true)}>{t("projects.new")}</button>
      </div>

      {projects.length === 0 ? (
        <div className="empty" style={{ padding: "56px 24px" }}>
          <p className="empty-title">{t("projects.empty")}</p>
          <p>{t("projects.emptySub")}</p>
          <button className="btn btn-primary" onClick={() => setCreating(true)}>{t("projects.new")}</button>
        </div>
      ) : (
        <div className="card">
          <div className="list">
            {projects.map((p) => (
              <div key={p.id} className="list-row clickable" onClick={() => nav(`/projects/${p.id}`)} role="button" tabIndex={0} onKeyDown={(e)=>e.key==="Enter"&&nav(`/projects/${p.id}`)}>
                <div style={{ width: 40, height: 40, borderRadius: 10, background: "var(--accent-soft)", color: "var(--accent)", display: "grid", placeItems: "center", fontWeight: 700, fontSize: 15, flex: "0 0 40px" }}>
                  {(p.name || "?").slice(0,1).toUpperCase()}
                </div>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <p className="list-title">{p.name}</p>
                  <p className="list-sub">{p.artist_name || "No artist"} · Updated {new Date(p.updated_at).toLocaleString()}</p>
                </div>
                <div className="row muted small" style={{ gap: 16 }}>
                  <span>{p.audio_count} audio</span>
                  <span>{p.video_count} videos</span>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {creating && (
        <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && setCreating(false)}>
          <div className="modal">
            <h2 className="modal-title">New project</h2>
            <p className="modal-sub">A project holds one song, its lyrics, footage, hooks, and generated videos.</p>
            {err && <div className="notice notice-danger" style={{ marginBottom: 14 }}>{err}</div>}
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
              <button className="btn btn-primary" onClick={create} disabled={!name.trim() || busy}>{busy ? "Creating…" : "Create project"}</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
