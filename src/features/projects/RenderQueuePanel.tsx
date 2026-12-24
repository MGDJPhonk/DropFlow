import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openPath } from "@tauri-apps/plugin-opener";
import { api, type GeneratedVideo, type QueueStatus, type RenderJob } from "../../lib/api";

export function RenderQueuePanel({
  jobs, videos, onChanged,
}: {
  jobs: RenderJob[];
  videos: GeneratedVideo[];
  onChanged: () => Promise<void>;
}) {
  const [progress, setProgress] = useState<Record<string, { progress: number; phase: string }>>({});
  const [status, setStatus] = useState<QueueStatus | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try { setStatus(await api.getQueueStatus()); await onChanged(); }
    catch (e) { setErr(String(e)); }
  }, [onChanged]);

  useEffect(() => {
    void api.getQueueStatus().then(setStatus).catch(() => {});
    let unsubs: (() => void)[] = [];
    void Promise.all([
      listen<{ jobId: string; progress: number; phase: string }>("render-progress", (ev) => {
        const p = ev.payload;
        setProgress((prev) => ({ ...prev, [p.jobId]: { progress: p.progress, phase: p.phase } }));
        if (p.phase === "completed" || p.phase === "failed" || p.phase === "canceled") {
          void refresh();
        }
      }),
      listen("queue-state", () => { void api.getQueueStatus().then(setStatus).catch(() => {}); }),
    ]).then((fns) => { unsubs = fns; });
    return () => unsubs.forEach((fn) => fn());
  }, [refresh]);

  const hasActive = jobs.some((j) => j.status === "queued" || j.status === "running");
  useEffect(() => {
    if (!hasActive) return;
    const id = window.setInterval(() => { void refresh(); }, 3000);
    return () => window.clearInterval(id);
  }, [hasActive, refresh]);

  async function cancel(id: string) {
    try { await api.cancelRenderJob(id); await refresh(); } catch (e) { setErr(String(e)); }
  }
  async function retry(id: string) {
    try { await api.retryRenderJob(id); await refresh(); } catch (e) { setErr(String(e)); }
  }
  async function setPaused(paused: boolean) {
    try { if (paused) await api.pauseRenderQueue(); else await api.resumeRenderQueue(); await refresh(); }
    catch (e) { setErr(String(e)); }
  }

  return (
    <div className="stack" style={{ gap: 12 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      <div className="row" style={{ flexWrap: "wrap", gap: 8 }}>
        {status?.paused
          ? <button className="btn btn-primary btn-sm" onClick={() => void setPaused(false)}>Resume queue</button>
          : <button className="btn btn-secondary btn-sm" onClick={() => void setPaused(true)}>Pause queue</button>}
        <button className="btn btn-ghost btn-sm" onClick={() => void refresh()}>Refresh</button>
        <span className="spacer" />
        {status && <span className="small muted">{status.running} running · {status.queued} queued · {status.completed} done · {status.failed} failed · {Math.round(status.free_disk_bytes / 1024 / 1024)} MB free</span>}
      </div>

      {jobs.length === 0 ? <p className="small muted" style={{ margin: 0 }}>No render jobs yet. Enqueue a render or batch to see live FFmpeg progress here.</p> : (
        <div className="list" style={{ border: "1px solid var(--border)", borderRadius: 10 }}>
          {jobs.slice(0, 20).map((j) => {
            const video = videos.find((v) => v.id === j.video_id);
            const live = progress[j.id];
            const pct = Math.round(((live?.progress ?? j.progress) || 0) * 100);
            return (
              <div key={j.id} className="list-row" style={{ alignItems: "flex-start" }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{video?.name || `Job ${j.id.slice(0, 8)}`}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>{j.status} · {live?.phase || j.phase || "queued"} · {pct}%</p>
                  {(j.status === "running" || j.status === "queued") && <div className="progress" style={{ marginTop: 8 }}><div className="progress-bar" style={{ width: `${pct}%` }} /></div>}
                  {j.error_message && <p className="small" style={{ color: "var(--danger)", margin: "6px 0 0", wordBreak: "break-word" }}>{j.error_message}</p>}
                </div>
                <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-end" }}>
                  {(j.status === "queued" || j.status === "running") && <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void cancel(j.id)}>Cancel</button>}
                  {(j.status === "failed" || j.status === "canceled") && <button className="btn btn-secondary btn-sm" onClick={() => void retry(j.id)}>Retry</button>}
                  {j.output_path && j.status === "completed" && (
                    <button className="btn btn-ghost btn-sm" onClick={() => void openPath(j.output_path!, undefined).catch((e) => setErr(String(e)))}>Open file</button>
                  )}
                  <span className={"pill " + (j.status === "completed" ? "pill-ok" : "")}>{j.status}</span>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
