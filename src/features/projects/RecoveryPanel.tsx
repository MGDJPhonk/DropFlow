import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type AutosaveState, type MissingMediaReport } from "../../lib/api";

export function RecoveryPanel({
  projectId, onReload, onRestoreAutosave,
}: {
  projectId: string;
  onReload: () => Promise<void>;
  onRestoreAutosave: (key: string, value: string) => void;
}) {
  const [report, setReport] = useState<MissingMediaReport | null>(null);
  const [labels, setLabels] = useState<Record<string, string>>({});
  const [autosaves, setAutosaves] = useState<AutosaveState[]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    const [rep, audio, footage, videos, as1, as2] = await Promise.all([
      api.findMissingMedia(projectId),
      api.listAudioSources(projectId),
      api.listFootage(projectId),
      api.listVideos(projectId),
      api.getAutosave(projectId, "lyrics"),
      api.getAutosave(projectId, "project"),
    ]);
    setReport(rep);
    const map: Record<string, string> = {};
    audio.forEach((a) => { map[a.id] = a.file_path; });
    footage.forEach((f) => { map[f.id] = f.file_path; });
    videos.forEach((v) => { map[v.id] = v.output_path || v.name; });
    setLabels(map);
    setAutosaves([as1, as2].filter((x): x is AutosaveState => !!x));
  }, [projectId]);

  useEffect(() => { void refresh().catch((e) => setErr(String(e))); }, [refresh]);

  async function relink(kind: "audio" | "footage" | "video", id: string) {
    const selected = await open({ multiple: false });
    if (!selected || typeof selected !== "string") return;
    setBusy(true); setErr(null);
    try {
      await api.relinkMedia({ projectId, kind, id, newPath: selected });
      await refresh();
      await onReload();
    } catch (e) { setErr(String(e)); }
    finally { setBusy(false); }
  }

  async function discard(key: string) {
    await api.clearAutosave(projectId, key);
    await refresh();
  }

  const missing = report
    ? ([
        ...report.audio_sources.map((id) => ({ kind: "audio" as const, id })),
        ...report.footage.map((id) => ({ kind: "footage" as const, id })),
        ...report.generated_videos.map((id) => ({ kind: "video" as const, id })),
      ])
    : [];

  if (missing.length === 0 && autosaves.length === 0) return null;

  return (
    <div className="card card-pad">
      <div className="card-header"><div><h3 className="card-title">Recovery &amp; media relink</h3><p className="card-sub">Local-first safeguards: recover unsaved drafts or relink files moved on disk.</p></div></div>
      {err && <div className="notice notice-danger" style={{ marginBottom: 12 }}>{err}</div>}
      {autosaves.length > 0 && (
        <div className="stack" style={{ gap: 8, marginBottom: 14 }}>
          <p className="section-title" style={{ margin: 0 }}>Unsaved drafts found</p>
          {autosaves.map((a) => (
            <div key={a.key} className="list-row" style={{ border: "1px solid var(--border)", borderRadius: 10, padding: 10 }}>
              <div style={{ flex: 1, minWidth: 0 }}>
                <p className="list-title" style={{ margin: 0 }}>{a.key === "lyrics" ? "Lyrics draft" : "Project details draft"}</p>
                <p className="list-sub" style={{ margin: "2px 0 0" }}>Saved automatically {new Date(a.updated_at).toLocaleString()}</p>
              </div>
              <div className="row">
                <button className="btn btn-secondary btn-sm" onClick={() => onRestoreAutosave(a.key, a.value)}>Restore</button>
                <button className="btn btn-ghost btn-sm" onClick={() => void discard(a.key)}>Discard</button>
              </div>
            </div>
          ))}
        </div>
      )}
      {missing.length > 0 && (
        <div className="stack" style={{ gap: 8 }}>
          <p className="section-title" style={{ margin: 0 }}>Missing media files ({missing.length})</p>
          {missing.map((m) => (
            <div key={`${m.kind}:${m.id}`} className="list-row" style={{ border: "1px solid var(--border)", borderRadius: 10, padding: 10 }}>
              <div style={{ flex: 1, minWidth: 0 }}>
                <p className="list-title" style={{ margin: 0 }}>{m.kind}: {labels[m.id] || m.id}</p>
                <p className="list-sub" style={{ margin: "2px 0 0" }}>File not found at its last known location.</p>
              </div>
              <button className="btn btn-secondary btn-sm" onClick={() => void relink(m.kind, m.id)} disabled={busy}>Relink…</button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
