import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type WhisperModelInfo, type WhisperRuntimeStatus } from "../../lib/api";

export function WhisperPanel() {
  const [runtime, setRuntime] = useState<WhisperRuntimeStatus | null>(null);
  const [models, setModels] = useState<WhisperModelInfo[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [language, setLanguage] = useState("auto");
  const [cliPath, setCliPath] = useState("");

  async function load() {
    const [rt, ms, settings] = await Promise.all([
      api.getWhisperRuntimeStatus(), api.listWhisperModels(), api.getSettings(),
    ]);
    setRuntime(rt);
    setModels(ms);
    setLanguage(typeof settings.whisper_language === "string" ? settings.whisper_language : "auto");
    setCliPath(typeof settings.whisper_cli_path === "string" ? settings.whisper_cli_path : "");
  }

  useEffect(() => {
    void load().catch((e) => setError(String(e)));
    let unsubs: (() => void)[] = [];
    void Promise.all([
      listen<{ modelId?: string; downloaded?: number; total?: number; done?: boolean; error?: string }>(
        "whisper-download-progress",
        (ev) => {
          const p = ev.payload;
          const key = p.modelId ?? "runtime";
          if (p.error) { setError(p.error); setProgress((prev) => ({ ...prev, [key]: "failed" })); }
          else if (p.done) {
            setProgress((prev) => { const next = { ...prev }; delete next[key]; return next; });
            void load();
          } else if (p.total && p.total > 0) {
            setProgress((prev) => ({ ...prev, [key]: `${Math.round((p.downloaded! / p.total!) * 100)}%` }));
          }
        },
      ),
      listen<{ downloaded: number; total?: number }>("whisper-runtime-progress", (ev) => {
        const p = ev.payload;
        setProgress((prev) => ({
          ...prev,
          runtime: p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : `${Math.round(p.downloaded / 1024 / 1024)} MB`,
        }));
      }),
    ]).then((fns) => { unsubs = fns; });
    return () => unsubs.forEach((fn) => fn());
  }, []);

  async function doDownloadRuntime() {
    setBusy("runtime"); setError(null);
    try { setRuntime(await api.downloadWhisperRuntime()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  async function saveCustomCli() {
    if (!cliPath.trim()) return;
    setBusy("cli"); setError(null);
    try { await api.setSetting("whisper_cli_path", cliPath.trim()); await load(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  async function doDownloadModel(id: string) {
    setBusy(id); setError(null);
    try { await api.downloadWhisperModel(id); await load(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  async function doDeleteModel(id: string) {
    setBusy(id); setError(null);
    try { await api.deleteWhisperModel(id); await load(); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  return (
    <div className="stack" style={{ gap: 14 }}>
      {error && <div className="notice notice-danger">{error}</div>}
      <div className="setting-row">
        <div>
          <p className="setting-label">Local Whisper runtime</p>
          <p className="setting-desc">
            Runs entirely on your machine (whisper.cpp CLI). No audio leaves your device.
            {runtime ? ` ${runtime.platform}` : ""}
          </p>
        </div>
        <div className="row" style={{ flexWrap: "wrap", justifyContent: "flex-end" }}>
          <span className={"pill " + (runtime?.installed ? "pill-ok" : "")}>
            {runtime?.installed ? `Ready (${runtime.version})` : "Not installed"}
          </span>
          {runtime?.supports_auto_install && (
            <button className="btn btn-secondary btn-sm" onClick={() => void doDownloadRuntime()} disabled={busy === "runtime"}>
              {busy === "runtime" ? "Downloading..." : progress.runtime ? `Runtime ${progress.runtime}` : "Download CLI runtime"}
            </button>
          )}
        </div>
      </div>

      {runtime?.installed && runtime.cli_path && (
        <p className="small muted" style={{ margin: 0, fontFamily: "var(--mono)", wordBreak: "break-all" }}>{runtime.cli_path}</p>
      )}

      <div className="row" style={{ gap: 8 }}>
        <input className="input" style={{ flex: 1 }} placeholder={runtime?.supports_auto_install ? "Optional: custom path to whisper-cli" : "Path to whisper-cli (e.g. from Homebrew)"} value={cliPath} onChange={(e) => setCliPath(e.target.value)} />
        <button className="btn btn-secondary btn-sm" onClick={() => void saveCustomCli()} disabled={busy === "cli" || !cliPath.trim()}>Use path</button>
      </div>

      <div className="setting-row">
        <div>
          <p className="setting-label">Transcription language</p>
          <p className="setting-desc">Auto-detect, or force a language for more reliable lyrics.</p>
        </div>
        <select className="select" style={{ width: 200 }} value={language} onChange={(e) => { setLanguage(e.target.value); void api.setSetting("whisper_language", e.target.value); }}>
          {["auto", "en", "es", "fr", "de", "it", "pt", "ja", "ko", "zh", "ru", "ar", "hi"].map((l) => (
            <option key={l} value={l}>{l === "auto" ? "Auto-detect" : l.toUpperCase()}</option>
          ))}
        </select>
      </div>

      <div style={{ borderTop: "1px solid var(--border)", paddingTop: 12 }}>
        <p className="setting-label" style={{ marginTop: 0 }}>Models</p>
        <p className="setting-desc" style={{ marginTop: 0 }}>Downloaded models are cached in the app data folder. Transcribe from any project with one click.</p>
        <div className="list" style={{ marginTop: 10 }}>
          {models.map((m) => (
            <div key={m.id} className="list-row">
              <div style={{ flex: 1, minWidth: 0 }}>
                <p className="list-title" style={{ margin: 0 }}>{m.display_name}</p>
                <p className="list-sub" style={{ margin: "2px 0 0" }}>
                  {(m.size_bytes / 1024 / 1024).toFixed(0)} MB · {m.status}
                  {progress[m.id] ? ` · ${progress[m.id]}` : ""}
                </p>
              </div>
              <div className="row">
                {m.status === "downloaded" ? (
                  <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void doDeleteModel(m.id)} disabled={busy === m.id}>Remove</button>
                ) : (
                  <button className="btn btn-secondary btn-sm" onClick={() => void doDownloadModel(m.id)} disabled={busy === m.id}>
                    {busy === m.id ? (progress[m.id] ? `Downloading ${progress[m.id]}` : "Starting...") : "Download"}
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
