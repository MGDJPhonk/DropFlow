import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, type FootageItem, type PixabayHit, type ProjectSummary } from "../../lib/api";
import { useAppStore } from "../../lib/store";

export function FootagePage() {
  const settings = useAppStore((s) => s.settings);
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [projectId, setProjectId] = useState("");
  const [items, setItems] = useState<FootageItem[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const [query, setQuery] = useState("");
  const [mediaType, setMediaType] = useState<"videos" | "images">("videos");
  const [hits, setHits] = useState<PixabayHit[]>([]);
  const [totalHits, setTotalHits] = useState(0);
  const [searching, setSearching] = useState(false);
  const [downloadingId, setDownloadingId] = useState<number | null>(null);
  const [downloadProgress, setDownloadProgress] = useState<string | null>(null);

  useEffect(() => { api.listProjects().then(ps => { setProjects(ps); if (ps[0]) setProjectId(ps[0].id); }).catch(e => setErr(String(e))); }, []);
  useEffect(() => { if (!projectId) { setItems([]); return; } api.listFootage(projectId).then(setItems).catch(e => setErr(String(e))); }, [projectId]);
  useEffect(() => {
    let unsub: (() => void) | undefined;
    void listen<{ hitId: number; downloaded: number; total?: number }>("pixabay-download-progress", (ev) => {
      const p = ev.payload;
      setDownloadingId(p.hitId);
      setDownloadProgress(p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : `${Math.round(p.downloaded / 1024 / 1024)} MB`);
    }).then((fn) => { unsub = fn; });
    return () => unsub?.();
  }, []);

  async function importClip() {
    if (!projectId) { setErr("Create/select a project first."); return; }
    const selected = await open({ multiple: false, filters: [{ name: "Video", extensions: ["mp4","mov","webm","mkv","avi"] }] });
    if (!selected || typeof selected !== "string") return;
    setBusy(true); setErr(null);
    try { await api.importFootageFile({ projectId, sourcePath: selected, copyIntoProject: true }); setItems(await api.listFootage(projectId)); }
    catch (e) { setErr(String(e)); } finally { setBusy(false); }
  }

  async function searchPixabay() {
    if (!query.trim()) return;
    setSearching(true); setErr(null);
    try {
      const res = await api.pixabaySearch(query.trim(), mediaType, 20);
      setHits(res.hits);
      setTotalHits(res.total);
    } catch (e) { setErr(String(e)); }
    finally { setSearching(false); }
  }

  async function downloadHit(hit: PixabayHit) {
    if (!projectId) { setErr("Select a project first."); return; }
    setDownloadingId(hit.id); setDownloadProgress("0%"); setErr(null);
    try {
      await api.pixabayDownload(projectId, hit);
      setItems(await api.listFootage(projectId));
    } catch (e) { setErr(String(e)); }
    finally { setDownloadingId(null); setDownloadProgress(null); }
  }

  return (
    <div className="stack" style={{ gap: 20, maxWidth: 1100 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Footage library</h3>
            <p className="card-sub">Import local video clips (copied into the project) or search Pixabay with your own API key. Attribution is saved with every downloaded clip.</p>
          </div>
          <div className="row">
            <select className="select" style={{ width: 240 }} value={projectId} onChange={(e) => setProjectId(e.target.value)}>
              <option value="">Select project...</option>
              {projects.map(p => <option key={p.id} value={p.id}>{p.name}</option>)}
            </select>
            <button className="btn btn-primary" onClick={() => void importClip()} disabled={busy || !projectId}>{busy ? "Importing..." : "Import clip"}</button>
          </div>
        </div>
        {items.length === 0 ? <div className="empty"><p className="empty-title">No footage yet</p><p>Import a local clip or download from Pixabay.</p></div> : (
          <div className="grid-3">
            {items.map(f => (
              <div key={f.id} className="card" style={{ overflow: "hidden" }}>
                {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
                <video src={convertFileSrc(f.file_path)} controls preload="metadata" style={{ width: "100%", aspectRatio: "16/9", background: "#000" }} />
                <div style={{ padding: 12 }}>
                  <p className="list-title" style={{ margin: 0 }}>{f.file_path.split(/[/\\]/).pop()}</p>
                  <p className="list-sub" style={{ margin: "4px 0 0" }}>{f.source}{f.duration_ms ? ` · ${Math.round(f.duration_ms / 1000)}s` : ""}{f.width ? ` · ${f.width}×${f.height}` : ""}</p>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Pixabay search</h3>
            <p className="card-sub">
              {settings?.pixabay_api_key_set
                ? "Free stock media from Pixabay. Files are downloaded to your project's local footage folder."
                : "Add your free Pixabay API key in Settings → Footage to enable search."}
            </p>
          </div>
          <span className={"pill " + (settings?.pixabay_api_key_set ? "pill-ok" : "")}>{settings?.pixabay_api_key_set ? "API key configured" : "API key needed"}</span>
        </div>
        <div className="row" style={{ flexWrap: "wrap" }}>
          <input className="input" style={{ flex: 1, minWidth: 220 }} placeholder="Search videos or images (e.g. city night, neon, ocean)" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); void searchPixabay(); } }} />
          <select className="select" style={{ width: 150 }} value={mediaType} onChange={(e) => setMediaType(e.target.value as "videos" | "images")}>
            <option value="videos">Videos</option>
            <option value="images">Images</option>
          </select>
          <button className="btn btn-primary" onClick={() => void searchPixabay()} disabled={searching || !query.trim() || !settings?.pixabay_api_key_set}>{searching ? "Searching..." : "Search"}</button>
        </div>
        {hits.length > 0 && <p className="small muted" style={{ margin: "10px 0 0" }}>{totalHits} results · showing {hits.length}</p>}
        {hits.length > 0 && (
          <div className="grid-3" style={{ marginTop: 14 }}>
            {hits.map((h) => (
              <div key={h.id} className="card" style={{ overflow: "hidden" }}>
                {h.preview_url ? <img src={h.preview_url} alt={h.title} style={{ width: "100%", aspectRatio: "16/9", objectFit: "cover", background: "#111" }} /> : <div style={{ aspectRatio: "16/9", background: "#111" }} />}
                <div style={{ padding: 12 }}>
                  <p className="list-title" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{h.title}</p>
                  <p className="list-sub" style={{ margin: "4px 0 0" }}>{h.author} · {h.media_type}{h.width ? ` · ${h.width}×${h.height}` : ""}</p>
                  <p className="small muted" style={{ margin: "6px 0 0", lineHeight: 1.4 }}>{h.attribution}</p>
                  <div className="row" style={{ marginTop: 10 }}>
                    <button className="btn btn-secondary btn-sm" onClick={() => void downloadHit(h)} disabled={!projectId || downloadingId === h.id}>
                      {downloadingId === h.id ? `Downloading ${downloadProgress ?? ""}` : "Download to project"}
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
