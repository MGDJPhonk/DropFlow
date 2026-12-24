import { useEffect, useState } from "react";
import { api, type CalendarEntry, type ProjectSummary, type ScheduledNotification } from "../../lib/api";
import { useAppStore } from "../../lib/store";

export function CalendarPage() {
  const settings = useAppStore((s) => s.settings);
  const [items, setItems] = useState<CalendarEntry[]>([]);
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [notifications, setNotifications] = useState<ScheduledNotification[]>([]);
  const [title, setTitle] = useState("");
  const [projectId, setProjectId] = useState("");
  const [platform, setPlatform] = useState("TikTok");
  const [scheduledAt, setScheduledAt] = useState("");
  const [notes, setNotes] = useState("");
  const [err, setErr] = useState<string | null>(null);

  async function load() {
    setItems(await api.listCalendarEntries());
    setNotifications(await api.listScheduledNotifications());
    try { setProjects(await api.listProjects()); } catch {}
  }
  useEffect(() => { void load().catch((e) => setErr(String(e))); }, []);

  async function sync() {
    await api.syncReminderNotifications();
    setNotifications(await api.listScheduledNotifications());
  }

  async function add() {
    if (!title.trim()) return;
    try {
      await api.upsertCalendarEntry({ title: title.trim(), projectId: projectId || null, platform, status: "planned", scheduledAt: scheduledAt ? new Date(scheduledAt).toISOString() : null, notes: notes || null });
      setTitle(""); setNotes(""); setScheduledAt("");
      await sync();
      await load();
    } catch (e) { setErr(String(e)); }
  }

  async function mark(id: string, status: string) {
    const it = items.find((i) => i.id === id);
    if (!it) return;
    await api.upsertCalendarEntry({ id: it.id, projectId: it.project_id, title: it.title, platform: it.platform, status, scheduledAt: it.scheduled_at, notes: it.notes });
    await sync();
    await load();
  }

  async function remove(id: string) {
    await api.deleteCalendarEntry(id);
    await sync();
    await load();
  }

  return (
    <div className="stack" style={{ gap: 20, maxWidth: 1100 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Publishing calendar</h3>
            <p className="card-sub">Plan posts locally. Native OS reminders fire for scheduled items while DropFlow is open (toggle in Settings).</p>
          </div>
          <span className={"pill " + (settings?.notifications_enabled !== false ? "pill-ok" : "")}>
            {settings?.notifications_enabled !== false ? "Native reminders on" : "Reminders off"}
          </span>
        </div>
        <div className="grid-3">
          <div className="field"><label className="label" htmlFor="cal-title">Title</label><input id="cal-title" className="input" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Post chorus teaser" /></div>
          <div className="field"><label className="label" htmlFor="cal-project">Project</label><select id="cal-project" className="select" value={projectId} onChange={(e) => setProjectId(e.target.value)}><option value="">(none)</option>{projects.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}</select></div>
          <div className="field"><label className="label" htmlFor="cal-platform">Platform</label><select id="cal-platform" className="select" value={platform} onChange={(e) => setPlatform(e.target.value)}><option>TikTok</option><option>Instagram Reels</option><option>YouTube Shorts</option><option>YouTube</option><option>Other</option></select></div>
          <div className="field"><label className="label" htmlFor="cal-time">Scheduled time</label><input id="cal-time" className="input" type="datetime-local" value={scheduledAt} onChange={(e) => setScheduledAt(e.target.value)} /></div>
          <div className="field" style={{ gridColumn: "span 2" }}><label className="label" htmlFor="cal-notes">Notes</label><input id="cal-notes" className="input" value={notes} onChange={(e) => setNotes(e.target.value)} placeholder="Caption / hashtags / notes" /></div>
        </div>
        <div style={{ marginTop: 14 }}><button className="btn btn-primary" onClick={() => void add()} disabled={!title.trim()}>Add to calendar</button></div>
      </div>

      <div className="card card-pad">
        <div className="card-header"><div><h3 className="card-title">Scheduled items</h3><p className="card-sub">Local only. Stored in your DropFlow database.</p></div></div>
        {items.length === 0 ? <div className="empty"><p className="empty-title">No scheduled posts</p><p>Add a post plan to keep releases organized.</p></div> : (
          <div className="list">
            {items.map((it) => (
              <div key={it.id} className="list-row" style={{ alignItems: "flex-start" }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0 }}>{it.title}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>{it.platform || "No platform"} · {it.status}{it.scheduled_at ? ` · ${new Date(it.scheduled_at).toLocaleString()}` : ""}</p>
                  {it.notes && <p className="small muted" style={{ margin: "4px 0 0" }}>{it.notes}</p>}
                </div>
                <div className="row">
                  {it.status !== "published" && <button className="btn btn-secondary btn-sm" onClick={() => void mark(it.id, "published")}>Mark published</button>}
                  {it.status !== "planned" && <button className="btn btn-ghost btn-sm" onClick={() => void mark(it.id, "planned")}>Mark planned</button>}
                  <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void remove(it.id)}>Delete</button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {notifications.length > 0 && (
        <div className="card card-pad">
          <div className="card-header"><div><h3 className="card-title">Reminder queue</h3><p className="card-sub">Native notifications are delivered when their fire time arrives.</p></div></div>
          <div className="list">
            {notifications.slice(0, 12).map((n) => (
              <div key={n.id} className="list-row">
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0 }}>{n.message}</p>
                  <p className="list-sub" style={{ margin: "2px 0 0" }}>Fires {new Date(n.fire_at).toLocaleString()} · {n.status}</p>
                </div>
                <span className={"pill " + (n.status === "fired" ? "pill-ok" : "")}>{n.status}</span>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
