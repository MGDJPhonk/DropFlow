import { useEffect, useState } from "react";
import { useAppStore, type Theme } from "../../lib/store";
import { setLocale, t, type Locale } from "../../i18n";
import { api, type AppInfo, type ScheduledNotification, type UpdateInfo } from "../../lib/api";
import { FfmpegPanel } from "./FfmpegPanel";
import { WhisperPanel } from "./WhisperPanel";

export function SettingsPage() {
  const settings = useAppStore((s) => s.settings);
  const setTheme = useAppStore((s) => s.setTheme);
  const hydrate = useAppStore((s) => s.hydrate);
  const refreshSettings = useAppStore((s) => s.refreshSettings);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [maxJobs, setMaxJobs] = useState(2);
  const [resolution, setResolution] = useState("1080p");
  const [fps, setFps] = useState(30);
  const [hwAccel, setHwAccel] = useState("auto");
  const [quality, setQuality] = useState("high");
  const [savedKey, setSavedKey] = useState<string | null>(null);
  const [hwInfo, setHwInfo] = useState<any>(null);
  const [diagPath, setDiagPath] = useState<string | null>(null);
  const [pixabayKey, setPixabayKey] = useState("");
  const [notificationsEnabled, setNotificationsEnabled] = useState(true);
  const [autoUpdate, setAutoUpdate] = useState(true);
  const [updateRepo, setUpdateRepo] = useState("dropflow-app/dropflow");
  const [scheduled, setScheduled] = useState<ScheduledNotification[]>([]);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void hydrate();
    void refreshSettings();
    api.getAppInfo().then(setInfo).catch(() => {});
    void api.listScheduledNotifications().then(setScheduled).catch(() => {});
  }, [hydrate, refreshSettings]);

  useEffect(() => {
    if (!settings) return;
    setMaxJobs(settings.max_parallel_jobs);
    setResolution(settings.default_resolution);
    setFps(settings.default_fps);
    setHwAccel(settings.hw_accel);
    setQuality(settings.render_quality);
    setNotificationsEnabled(settings.notifications_enabled ?? true);
    setAutoUpdate(settings.auto_update_check ?? true);
    setUpdateRepo(settings.update_repo ?? "dropflow-app/dropflow");
  }, [settings]);

  function flash(key: string) {
    setSavedKey(key);
    setTimeout(() => setSavedKey((k) => (k === key ? null : k)), 1200);
  }

  async function save(key: string, value: unknown) {
    try { await api.setSetting(key, value); await refreshSettings(); flash(key); }
    catch (e) { setError(String(e)); }
  }

  async function doDetectHw() {
    setBusy("hw");
    try { setHwInfo(await api.detectHwAccel()); } catch (e) { setHwInfo({ error: String(e) }); }
    finally { setBusy(null); }
  }

  async function doExportDiag() {
    setBusy("diag");
    try { setDiagPath(await api.exportDiagnostics()); } catch (e) { setDiagPath(String(e)); }
    finally { setBusy(null); }
  }

  async function savePixabayKey() {
    setBusy("pixabay"); setError(null);
    try {
      await api.setPixabayApiKey(pixabayKey.trim());
      setPixabayKey("");
      flash("pixabay_api_key");
      await refreshSettings();
    } catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  async function doSyncReminders() {
    setBusy("reminders"); setError(null);
    try { setScheduled(await api.syncReminderNotifications()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  async function doCheckUpdates() {
    setBusy("updates"); setError(null);
    try { setUpdateInfo(await api.checkForUpdates()); }
    catch (e) { setError(String(e)); }
    finally { setBusy(null); }
  }

  const theme = settings?.theme ?? "light";

  return (
    <div className="stack" style={{ gap: 20, maxWidth: 980 }}>
      {error && <div className="notice notice-danger">{error}</div>}
      <p className="muted" style={{ margin: 0 }}>Configure how DropFlow renders, stores files, and notifies you. Settings are saved locally on this device.</p>

      <Section title={t("settings.general")} sub="Appearance and language.">
        <Row label="Theme" desc="Choose a light, dark, or system appearance.">
          <select className="select" style={{ width: 200 }} value={theme} onChange={async (e) => { await setTheme(e.target.value as Theme); flash("theme"); }}>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
            <option value="system">System</option>
          </select>
        </Row>
        <Row label="Language" desc="Interface language for navigation and common actions. Saved locally.">
          <select className="select" style={{ width: 200 }} value={(settings?.language as Locale) ?? "en"} onChange={(e) => { const v = e.target.value as Locale; setLocale(v); void save("language", v); }}>
            <option value="en">English</option>
            <option value="es">Español</option>
            <option value="fr">Français</option>
          </select>
        </Row>
      </Section>

      <Section title={t("settings.mediaTools")} sub="FFmpeg powers all rendering, audio variants, and subtitle previews.">
        <FfmpegPanel />
      </Section>

      <Section title={t("settings.rendering")} sub="Defaults for new videos. You can override these per render.">
        <Row label="Default resolution" desc="Higher resolutions look sharper but take longer to render.">
          <select className="select" style={{ width: 200 }} value={resolution} onChange={(e) => { setResolution(e.target.value); void save("default_resolution", e.target.value); }}>
            <option value="720p">720p</option>
            <option value="1080p">1080p</option>
            <option value="1440p">1440p</option>
            <option value="4k">4K</option>
          </select>
        </Row>
        <Row label="Default frame rate" desc="30 FPS is a good default for promo videos.">
          <select className="select" style={{ width: 200 }} value={fps} onChange={(e) => { const v = Number(e.target.value); setFps(v); void save("default_fps", v); }}>
            <option value={24}>24 FPS</option>
            <option value={30}>30 FPS</option>
            <option value={60}>60 FPS</option>
          </select>
        </Row>
        <Row label="Hardware acceleration" desc="Use your GPU when available. DropFlow always falls back to CPU if needed.">
          <select className="select" style={{ width: 200 }} value={hwAccel} onChange={(e) => { setHwAccel(e.target.value); void save("hw_accel", e.target.value); }}>
            <option value="auto">Auto (recommended)</option>
            <option value="nvenc">NVIDIA NVENC</option>
            <option value="amf">AMD AMF</option>
            <option value="qsv">Intel Quick Sync</option>
            <option value="videotoolbox">Apple VideoToolbox</option>
            <option value="cpu">CPU only</option>
          </select>
        </Row>
        <Row label="Render quality" desc="Higher quality uses a slower encode and larger files.">
          <select className="select" style={{ width: 200 }} value={quality} onChange={(e) => { setQuality(e.target.value); void save("render_quality", e.target.value); }}>
            <option value="draft">Draft</option>
            <option value="standard">Standard</option>
            <option value="high">High</option>
            <option value="max">Maximum</option>
          </select>
        </Row>
        <Row label="Max parallel renders" desc="How many videos DropFlow renders at the same time. Lower is safer on slower machines.">
          <input className="input" style={{ width: 120 }} type="number" min={1} max={8} value={maxJobs} onChange={(e) => { const v = Math.max(1, Math.min(8, Number(e.target.value) || 1)); setMaxJobs(v); void save("max_parallel_jobs", v); }} />
        </Row>
        <Row label="Hardware detection" desc="Detect available FFmpeg encoders on this machine.">
          <div className="stack" style={{ gap: 8, alignItems: "flex-end" }}>
            <button className="btn btn-secondary btn-sm" onClick={() => void doDetectHw()} disabled={busy === "hw"}>{busy === "hw" ? "Detecting..." : "Detect encoders"}</button>
            {hwInfo && <code className="small muted" style={{ fontFamily: "var(--mono)", maxWidth: 420, textAlign: "right" }}>{JSON.stringify(hwInfo)}</code>}
          </div>
        </Row>
      </Section>

      <Section title={t("settings.whisper")} sub="Download the whisper.cpp CLI and models once; transcribe lyrics offline.">
        <WhisperPanel />
      </Section>

      <Section title={t("settings.footage")} sub="Pixabay and your local footage library.">
        <Row label="Pixabay API key" desc="Optional. Add your own free key to search and download stock footage in Footage Library. Your key is stored locally and never logged.">
          <div className="row" style={{ flexWrap: "wrap" }}>
            <span className={"pill " + (settings?.pixabay_api_key_set ? "pill-ok" : "")}>{(settings as any)?.pixabay_api_key_set ? "Configured" : "Not configured"}</span>
            <input className="input" style={{ width: 220 }} type="password" placeholder="Paste API key" value={pixabayKey} onChange={(e) => setPixabayKey(e.target.value)} />
            <button className="btn btn-secondary btn-sm" onClick={() => void savePixabayKey()} disabled={busy === "pixabay" || !pixabayKey.trim()}>{busy === "pixabay" ? "Saving..." : "Save key"}</button>
            {settings?.pixabay_api_key_set && <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void savePixabayApiKeyClear()}>Clear</button>}
          </div>
        </Row>
      </Section>

      <Section title={t("settings.notifications")} sub="Native OS reminders for your publishing schedule.">
        <Row label="Native reminders" desc="Deliver due calendar reminders through your operating system's notification center.">
          <label className="toggle">
            <input type="checkbox" checked={notificationsEnabled} onChange={(e) => { setNotificationsEnabled(e.target.checked); void save("notifications_enabled", e.target.checked); void api.syncReminderNotifications().then(setScheduled).catch(() => {}); }} />
            <span className="toggle-track" />
          </label>
        </Row>
        <Row label="Scheduled notifications" desc={`${scheduled.filter((s) => s.status === "pending").length} pending · sync rebuilds pending reminders from calendar entries.`}>
          <button className="btn btn-secondary btn-sm" onClick={() => void doSyncReminders()} disabled={busy === "reminders"}>{busy === "reminders" ? "Syncing..." : "Sync reminders"}</button>
        </Row>
        {scheduled.length > 0 && (
          <div className="list" style={{ border: "1px solid var(--border)", borderRadius: 10 }}>
            {scheduled.slice(0, 8).map((n) => (
              <div key={n.id} className="list-row">
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0 }}>{n.message}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>{new Date(n.fire_at).toLocaleString()} · {n.status}</p>
                </div>
              </div>
            ))}
          </div>
        )}
      </Section>

      <Section title={t("settings.updates")} sub="Optional GitHub Releases checks. Downloads and installs are always explicit.">
        <Row label="Check for releases" desc="When enabled, DropFlow checks GitHub Releases on launch. No silent installs or telemetry.">
          <label className="toggle">
            <input type="checkbox" checked={autoUpdate} onChange={(e) => { setAutoUpdate(e.target.checked); void save("auto_update_check", e.target.checked); }} />
            <span className="toggle-track" />
          </label>
        </Row>
        <Row label="Releases repository" desc="Owner/repo used for GitHub Releases lookups.">
          <input className="input" style={{ width: 260 }} value={updateRepo} onChange={(e) => setUpdateRepo(e.target.value)} onBlur={() => { if (updateRepo.includes("/")) void save("update_repo", updateRepo.trim()); }} />
        </Row>
        <Row label="Check now" desc="Manual check for a newer version.">
          <button className="btn btn-secondary btn-sm" onClick={() => void doCheckUpdates()} disabled={busy === "updates"}>{busy === "updates" ? "Checking..." : "Check for updates"}</button>
        </Row>
        {updateInfo && (
          <div className="notice" style={{ marginTop: 10 }}>
            {updateInfo.available
              ? `Version ${updateInfo.latest_version} is available (you have ${updateInfo.current_version}). ${updateInfo.installer ? `Installer: ${updateInfo.installer.name}` : "Open release notes from the update banner."}`
              : `You are up to date (${updateInfo.current_version}).`}
          </div>
        )}
      </Section>

      <Section title={t("settings.storage")} sub="Where DropFlow keeps project data.">
        <Row label="App data folder" desc="Projects, database, models, and cache live here.">
          <code className="small muted" style={{ fontFamily: "var(--mono)", wordBreak: "break-all", textAlign: "right", maxWidth: 420 }}>{info?.data_dir ?? "."}</code>
        </Row>
      </Section>

      <Section title={t("settings.about")} sub="Version and diagnostics.">
        <Row label="DropFlow version" desc="Local-first. No account required. Apache-2.0.">
          <span className="small muted">{info?.version ?? "0.1.0"} - {info?.os ?? ""} {info?.arch ?? ""}</span>
        </Row>
        <Row label="Diagnostics" desc="Export a local diagnostic report for troubleshooting. No automatic telemetry.">
          <div className="stack" style={{ gap: 8, alignItems: "flex-end" }}>
            <button className="btn btn-secondary btn-sm" onClick={() => void doExportDiag()} disabled={busy === "diag"}>{busy === "diag" ? "Exporting..." : "Export report"}</button>
            {diagPath && <code className="small muted" style={{ fontFamily: "var(--mono)", maxWidth: 420, textAlign: "right" }}>{diagPath}</code>}
          </div>
        </Row>
      </Section>

      {savedKey && <div className="notice" style={{ position: "fixed", bottom: 24, right: 24, width: "auto", boxShadow: "var(--shadow)" }}>Saved.</div>}
    </div>
  );

  async function savePixabayApiKeyClear() {
    await api.setPixabayApiKey("");
    flash("pixabay_api_key");
    await refreshSettings();
  }
}

function Section({ title, sub, children }: { title: string; sub: string; children: React.ReactNode }) {
  return (
    <div className="card card-pad">
      <div className="card-header">
        <div>
          <h3 className="card-title">{title}</h3>
          <p className="card-sub">{sub}</p>
        </div>
      </div>
      <div>{children}</div>
    </div>
  );
}

function Row({ label, desc, children }: { label: string; desc: string; children: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div>
        <p className="setting-label">{label}</p>
        <p className="setting-desc">{desc}</p>
      </div>
      <div style={{ flex: "0 0 auto" }}>{children}</div>
    </div>
  );
}
