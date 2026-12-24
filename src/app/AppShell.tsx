import { NavLink, Outlet, useLocation } from "react-router-dom";
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useAppStore } from "../lib/store";
import { t } from "../i18n";
import { api, type AppInfo, type QueueStatus, type UpdateInfo } from "../lib/api";

const nav = [
  { to: "/", labelKey: "nav.home", icon: HomeIcon },
  { to: "/projects", labelKey: "nav.projects", icon: ProjectsIcon },
  { to: "/footage", labelKey: "nav.footage", icon: FootageIcon },
  { to: "/templates", labelKey: "nav.templates", icon: TemplatesIcon },
  { to: "/calendar", labelKey: "nav.calendar", icon: CalendarIcon },
  { to: "/settings", labelKey: "nav.settings", icon: SettingsIcon },
] as const;

export function AppShell() {
  const resolvedTheme = useAppStore((s) => s.resolvedTheme);
  const settings = useAppStore((s) => s.settings);
  const hydrate = useAppStore((s) => s.hydrate);
  const loc = useLocation();
  const [reminder, setReminder] = useState<string | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [queue, setQueue] = useState<QueueStatus | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateProgress, setUpdateProgress] = useState<string | null>(null);
  const [installerPath, setInstallerPath] = useState<string | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  useEffect(() => { void hydrate(); }, [hydrate]);
  useEffect(() => { document.documentElement.dataset.theme = resolvedTheme; }, [resolvedTheme]);
  useEffect(() => { void api.getAppInfo().then(setInfo).catch(() => {}); }, []);

  useEffect(() => {
    const refreshQueue = () => { void api.getQueueStatus().then(setQueue).catch(() => {}); };
    refreshQueue();
    const id = window.setInterval(refreshQueue, 5000);
    let unsubs: (() => void)[] = [];
    void Promise.all([
      listen("render-progress", refreshQueue),
      listen("queue-state", refreshQueue),
      listen<{ downloaded: number; total?: number }>("update-download-progress", (ev) => {
        const p = ev.payload;
        setUpdateProgress(p.total ? `${Math.round((p.downloaded / p.total) * 100)}%` : `${Math.round(p.downloaded / 1024 / 1024)} MB`);
      }),
    ]).then((fns) => { unsubs = fns; });
    return () => { window.clearInterval(id); unsubs.forEach((fn) => fn()); };
  }, []);

  const updateChecked = useRef(false);
  useEffect(() => {
    if (updateChecked.current || !settings || !(settings.auto_update_check ?? true)) return;
    updateChecked.current = true;
    void api.checkForUpdates().then((u) => { if (u.available && !u.dismissed) setUpdate(u); }).catch(() => {});
  }, [settings]);

  useEffect(() => {
    const seen = new Set<string>();
    const tick = async () => {
      try {
        const due = await api.listDueReminders();
        const fresh = due.find((d) => !seen.has(d.id));
        if (fresh) { seen.add(fresh.id); setReminder(`Reminder: ${fresh.title} (${new Date(fresh.scheduled_at).toLocaleString()})`); }
      } catch { /* ignore when backend unavailable */ }
    };
    void tick();
    const id = window.setInterval(tick, 60000);
    return () => window.clearInterval(id);
  }, []);

  async function downloadInstaller() {
    if (!update?.installer) return;
    setUpdateError(null);
    setUpdateProgress("0%");
    try {
      const path = await api.downloadUpdate(update.installer);
      setInstallerPath(path);
      setUpdateProgress(null);
    } catch (e) { setUpdateError(String(e)); setUpdateProgress(null); }
  }

  const title = nav.find((n) => n.to === (loc.pathname === "/" ? "/" : "/" + loc.pathname.split("/")[1]))?.labelKey ?? "nav.home";
  const activeRenders = (queue?.running ?? 0) + (queue?.queued ?? 0);

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark" aria-hidden>
            <svg width="22" height="22" viewBox="0 0 24 24" fill="none"><path d="M12 3v10.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"/><path d="M8.5 10.5 12 14l3.5-3.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"/><path d="M5 17.5c0 1.1 3.1 2.5 7 2.5s7-1.4 7-2.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"/></svg>
          </div>
          <span className="brand-name">DropFlow</span>
        </div>
        <nav className="nav" aria-label="Main">
          {nav.map((item) => (
            <NavLink key={item.to} to={item.to} end={item.to === "/"} className={({ isActive }) => "nav-item" + (isActive ? " active" : "")}>
              <item.icon />
              <span>{t(item.labelKey)}</span>
            </NavLink>
          ))}
        </nav>
        <div className="sidebar-foot">
          <div className="muted small">Local-first. No account.</div>
          <div className="muted small">v{info?.version ?? "0.1.0"}</div>
        </div>
      </aside>
      <div className="main">
        <header className="topbar">
          <div>
            <p className="eyebrow">DropFlow</p>
            <h1 className="page-title">{t(title)}</h1>
          </div>
          <div className="topbar-right">
            <span className="pill pill-ok"><span className="dot" />Local</span>
            {queue && activeRenders > 0 && (
              <span className="pill" title={`${queue.running} running, ${queue.queued} queued, ${Math.round(queue.free_disk_bytes / 1024 / 1024)} MB free`}>
                {queue.paused ? "Queue paused" : `${queue.running} rendering · ${queue.queued} queued`}
              </span>
            )}
            {queue?.paused && activeRenders === 0 && <span className="pill">Queue paused</span>}
          </div>
        </header>
        <main className="content">
          {update && update.available && !update.dismissed && (
            <div className="notice notice-warn" style={{ marginBottom: 12, display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="row" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
                <div>
                  <strong>Update available: {update.latest_version}</strong>
                  <span className="small muted"> · {update.release_name || "New release"}</span>
                  <p className="small muted" style={{ margin: "4px 0 0" }}>Downloads from GitHub Releases. You choose when to install — DropFlow never installs silently.</p>
                </div>
                <div className="row" style={{ flexWrap: "wrap" }}>
                  {update.installer && !installerPath && (
                    <button className="btn btn-primary btn-sm" onClick={() => void downloadInstaller()} disabled={!!updateProgress}>
                      {updateProgress ? `Downloading ${updateProgress}` : `Download ${update.installer.name}`}
                    </button>
                  )}
                  {installerPath && (
                    <button className="btn btn-primary btn-sm" onClick={() => void api.openInstaller(installerPath).catch((e) => setUpdateError(String(e)))}>Open installer</button>
                  )}
                  <button className="btn btn-secondary btn-sm" onClick={() => void openUrl(update.page_url)}>Release notes</button>
                  <button className="btn btn-ghost btn-sm" onClick={() => { void api.dismissUpdate(update.latest_version); setUpdate(null); }}>Dismiss</button>
                </div>
              </div>
              {installerPath && <code className="small muted" style={{ fontFamily: "var(--mono)", wordBreak: "break-all" }}>{installerPath}</code>}
              {updateError && <div className="small" style={{ color: "var(--danger)" }}>{updateError}</div>}
            </div>
          )}
          {reminder && <div className="notice" style={{ marginBottom: 12, display: "flex", justifyContent: "space-between", gap: 12 }}><span>{reminder}</span><button className="btn btn-ghost btn-sm" onClick={() => setReminder(null)}>Dismiss</button></div>}
          <Outlet />
        </main>
      </div>
    </div>
  );
}

function HomeIcon() { return <svg viewBox="0 0 24 24" className="icon"><path d="M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-4.5v-5h-5v5H5a1 1 0 0 1-1-1v-9.5Z" stroke="currentColor" strokeWidth="1.6" fill="none" strokeLinejoin="round"/></svg>; }
function ProjectsIcon() { return <svg viewBox="0 0 24 24" className="icon"><path d="M4 7.5A1.5 1.5 0 0 1 5.5 6h4l1.2 1.5H18.5A1.5 1.5 0 0 1 20 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5v-10Z" stroke="currentColor" strokeWidth="1.6" fill="none"/></svg>; }
function FootageIcon() { return <svg viewBox="0 0 24 24" className="icon"><rect x="3" y="5" width="18" height="14" rx="2" stroke="currentColor" strokeWidth="1.6" fill="none"/><path d="m10 9 5 3-5 3V9Z" fill="currentColor"/></svg>; }
function TemplatesIcon() { return <svg viewBox="0 0 24 24" className="icon"><path d="M5 4.5h9l5 5V19.5A1.5 1.5 0 0 1 17.5 21h-12A1.5 1.5 0 0 1 4 19.5v-13A1.5 1.5 0 0 1 5.5 4.5Z" stroke="currentColor" strokeWidth="1.6" fill="none"/><path d="M14 4.5V9h4.5" stroke="currentColor" strokeWidth="1.6"/></svg>; }
function CalendarIcon() { return <svg viewBox="0 0 24 24" className="icon"><rect x="3.5" y="5" width="17" height="15.5" rx="2" stroke="currentColor" strokeWidth="1.6" fill="none"/><path d="M8 3.5V7M16 3.5V7M3.5 9.5h17" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round"/></svg>; }
function SettingsIcon() { return <svg viewBox="0 0 24 24" className="icon"><path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z" stroke="currentColor" strokeWidth="1.6" fill="none"/><path d="M4.5 12a7.4 7.4 0 0 1 .1-1l-2.1-1.6 2-3.4 2.5 1a7.7 7.7 0 0 1 1.7-1l.4-2.7h4l.4 2.7c.6.2 1.2.6 1.7 1l2.5-1 2 3.4-2.1 1.6a7.4 7.4 0 0 1 0 2l2.1 1.6-2 3.4-2.5-1c-.5.4-1.1.8-1.7 1l-.4 2.7h-4l-.4-2.7a7.7 7.7 0 0 1-1.7-1l-2.5 1-2-3.4 2.1-1.6a7.4 7.4 0 0 1-.1-1Z" stroke="currentColor" strokeWidth="1.2" fill="none"/></svg>; }
