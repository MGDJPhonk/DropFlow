import { useEffect, useState } from "react";
import { open, save, message } from "@tauri-apps/plugin-dialog";
import { api, type Template } from "../../lib/api";

export function TemplatesPage() {
  const [items, setItems] = useState<Template[]>([]);
  const [name, setName] = useState("");
  const [kind, setKind] = useState("style");
  const [configJson, setConfigJson] = useState('{"width":1080,"height":1920,"fps":30}');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function load() { setItems(await api.listTemplates()); }
  useEffect(() => { void load().catch((e) => setErr(String(e))); }, []);

  async function create() {
    if (!name.trim()) return;
    setBusy(true); setErr(null);
    try {
      JSON.parse(configJson);
      await api.saveTemplate({ name: name.trim(), kind, configJson });
      setName("");
      await load();
    } catch (e) { setErr(String(e)); }
    finally { setBusy(false); }
  }

  async function remove(id: string) {
    setErr(null);
    try { await api.deleteTemplate(id); await load(); }
    catch (e) { setErr(String(e)); }
  }

  async function exportOne(t: Template) {
    const dest = await save({ defaultPath: `${t.name.replace(/[^a-z0-9-_ ]/gi, "_")}.json`, filters: [{ name: "DropFlow Template", extensions: ["json"] }] });
    if (!dest || typeof dest !== "string") return;
    try {
      const path = await api.exportTemplateFile(t.id, dest);
      await message(`Template exported to:\n${path}`, { title: "Exported", kind: "info" });
    } catch (e) { setErr(String(e)); }
  }

  async function importOne() {
    const selected = await open({ multiple: false, filters: [{ name: "DropFlow Template", extensions: ["json"] }] });
    if (!selected || typeof selected !== "string") return;
    setErr(null);
    try { await api.importTemplateFile(selected); await load(); }
    catch (e) { setErr(String(e)); }
  }

  return (
    <div className="stack" style={{ gap: 20, maxWidth: 1100 }}>
      {err && <div className="notice notice-danger">{err}</div>}
      <div className="card card-pad">
        <div className="card-header">
          <div>
            <h3 className="card-title">Templates</h3>
            <p className="card-sub">Reusable style and batch configurations stored locally. Export/import as .json to move them between machines.</p>
          </div>
          <button className="btn btn-secondary btn-sm" onClick={() => void importOne()}>Import template</button>
        </div>
        {items.length === 0 ? <div className="empty"><p className="empty-title">No templates</p><p>Built-in templates appear here on first launch.</p></div> : (
          <div className="list">
            {items.map((t) => (
              <div key={t.id} className="list-row" style={{ alignItems: "flex-start" }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p className="list-title" style={{ margin: 0 }}>{t.name} <span className="pill" style={{ marginLeft: 6 }}>{t.kind}</span>{t.is_builtin && <span className="pill pill-ok" style={{ marginLeft: 6 }}>Built-in</span>}</p>
                  <code className="small muted" style={{ display: "block", marginTop: 6, fontFamily: "var(--mono)", wordBreak: "break-all" }}>{t.config_json}</code>
                </div>
                <div className="row">
                  <button className="btn btn-ghost btn-sm" onClick={() => void exportOne(t)}>Export</button>
                  {!t.is_builtin && <button className="btn btn-ghost btn-sm btn-danger" onClick={() => void remove(t.id)}>Delete</button>}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="card card-pad">
        <div className="card-header"><div><h3 className="card-title">Create custom template</h3><p className="card-sub">Save a JSON config for your go-to export settings.</p></div></div>
        <div className="grid-3">
          <div className="field"><label className="label" htmlFor="tpl-name">Name</label><input id="tpl-name" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="My vertical promo" /></div>
          <div className="field"><label className="label" htmlFor="tpl-kind">Kind</label><select id="tpl-kind" className="select" value={kind} onChange={(e) => setKind(e.target.value)}><option value="style">Style</option><option value="batch">Batch</option><option value="timeline">Timeline</option></select></div>
          <div className="field"><label className="label" htmlFor="tpl-json">Config JSON</label><input id="tpl-json" className="input" value={configJson} onChange={(e) => setConfigJson(e.target.value)} /></div>
        </div>
        <div style={{ marginTop: 14 }}><button className="btn btn-primary" onClick={() => void create()} disabled={busy || !name.trim() || !configJson.trim()}>{busy ? "Saving..." : "Save template"}</button></div>
      </div>
    </div>
  );
}
