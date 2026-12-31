import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { platform } from "@tauri-apps/plugin-os";
import { api, type FfmpegManagerStatus } from "../../lib/api";

export function FfmpegPanel() {
  const [status, setStatus] = useState<FfmpegManagerStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isWindows, setIsWindows] = useState(true);

  useEffect(() => {
    try { setIsWindows(platform() === "windows"); } catch { /* keep default */ }
    void api.getFfmpegManagerStatus().then(setStatus).catch((e) => setError(String(e)));
    let unsub: (() => void) | undefined;
    void listen<{ downloaded: number; total?: number; done?: boolean }>("ffmpeg-download-progress", (ev) => {
      const p = ev.payload;
      if (p.done) { setProgress(null); void api.getFfmpegManagerStatus().then(setStatus); }
      else if (p.total && p.total > 0) setProgress(`${Math.round((p.downloaded / p.total) * 100)}%`);
      else setProgress(`${Math.round(p.downloaded / 1024 / 1024)} MB`);
    }).then((fn) => { unsub = fn; });
    return () => unsub?.();
  }, []);

  async function doDownload() {
    setBusy(true); setError(null);
    try { setStatus(await api.downloadManagedFfmpeg()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); setProgress(null); }
  }

  async function setMode(mode: string) {
    setBusy(true); setError(null);
    try { setStatus(await api.setFfmpegSource(mode)); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }

  return (
    <div className="stack" style={{ gap: 12 }}>
      {error && <div className="notice notice-danger">{error}</div>}
      <div className="setting-row">
        <div>
          <p className="setting-label">FFmpeg / ffprobe</p>
          <p className="setting-desc">
            {isWindows
              ? "Used for every render and audio variant. Use system binaries or let DropFlow manage a local LGPL-friendly essentials build (~120 MB)."
              : "Used for every render and audio variant. Install FFmpeg on PATH (macOS: brew install ffmpeg · Linux: sudo apt install ffmpeg) and DropFlow will detect it automatically."}
          </p>
        </div>
        <div className="stack" style={{ gap: 6, alignItems: "flex-end" }}>
          <span className={"pill " + (status?.current_path ? "pill-ok" : "")}>
            {status?.current_path ? "Available" : "Missing"}
          </span>
          <select className="select" style={{ width: 190 }} value={status?.source_mode ?? "auto"} onChange={(e) => void setMode(e.target.value)} disabled={busy}>
            <option value="auto">{isWindows ? "Auto (managed then system)" : "Auto (find on PATH)"}</option>
            <option value="system">System PATH only</option>
            {isWindows && <option value="managed">Managed download only</option>}
          </select>
        </div>
      </div>
      {status?.version && <p className="small muted" style={{ margin: 0, fontFamily: "var(--mono)" }}>{status.version}</p>}
      {status?.ffprobe_path && <p className="small muted" style={{ margin: 0, fontFamily: "var(--mono)", wordBreak: "break-all" }}>{status.ffprobe_path}</p>}
      {isWindows && (
        <div className="row" style={{ justifyContent: "flex-end", gap: 8 }}>
          <span className="small muted">{status ? `${Math.round(status.free_disk_bytes / 1024 / 1024)} MB free` : ""}</span>
          <button className="btn btn-secondary btn-sm" onClick={() => void doDownload()} disabled={busy}>
            {busy ? (progress ? `Downloading ${progress}` : "Working...") : status?.managed_version ? "Update managed FFmpeg" : "Download managed FFmpeg"}
          </button>
        </div>
      )}
    </div>
  );
}
