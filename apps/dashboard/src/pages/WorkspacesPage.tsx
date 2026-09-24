import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { Bdg } from "../atoms/Bdg";
import { normalizeWorkspaces } from "../hooks/useWorkspaceSync";
import { PageHead } from "../atoms/PageHead";
import { useDashboardStore } from "../stores/useDashboardStore";
import { ConfirmDialog } from "../molecules/ConfirmDialog";

export default function WorkspacesPage() {
  const workspaces = useDashboardStore((s) => s.workspaces);
  const refreshProjects = () => {
    setLoading(true);
    api.workspaces
      .list()
      .then((ws) => useDashboardStore.getState().setWorkspaces(normalizeWorkspaces(ws)))
      .catch(() => {})
      .finally(() => setLoading(false));
  };
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [showDelete, setShowDelete] = useState<string | null>(null);
  const [form, setForm] = useState({
    id: "",
    name: "",
    root: "",
    storage_mode: "local_only",
    runtime_mode: "external_ide_subagent",
  });

  const _reload = useCallback(() => {
    refreshProjects();
    // biome-ignore lint/correctness/useExhaustiveDependencies: refreshProjects is stable from parent
  }, [refreshProjects]);

  useEffect(() => {
    refreshProjects();
  }, []);

  const create = async () => {
    const id = form.id.trim();
    const name = form.name.trim();
    const root = form.root.trim();
    if (!id || !name || !root) {
      setError("ID, display name, and root path are required.");
      return;
    }
    setError("");
    try {
      await api.workspaces.create({
        id,
        name,
        roots: [root],
        storage_mode: form.storage_mode,
        runtime_mode: form.runtime_mode,
        created_at: new Date().toISOString(),
      });
      setForm({
        id: "",
        name: "",
        root: "",
        storage_mode: "local_only",
        runtime_mode: "external_ide_subagent",
      });
      refreshProjects();
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async (id: string) => {
    try {
      await api.workspaces.delete(id);
      refreshProjects();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.02" title="Workspaces" />
      {error && <div className="text-[var(--danger)] text-[0.8rem] py-1.5">{error}</div>}
      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)]">
        <div className="mb-3.5 text-[0.69rem] font-semibold uppercase tracking-[0.1em] text-[var(--t3)]">New Workspace</div>
        <div className="grid grid-cols-2 gap-[9px] mb-2.5" >
          <input
            className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
            placeholder="ID — lowercase slug"
            value={form.id}
            onChange={(e) => setForm({ ...form, id: e.target.value })}
          />
          <input
            className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
            placeholder="Display name"
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
          />
          <input
            className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
            placeholder="Root path"
            value={form.root}
            onChange={(e) => setForm({ ...form, root: e.target.value })}
          />
          <select
            className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]"
            value={form.storage_mode}
            onChange={(e) => setForm({ ...form, storage_mode: e.target.value })}
          >
            <option value="local_only">Local Only</option>
            <option value="local_plus_backup">Local + Backup</option>
            <option value="online_only">Online Only (⚠)</option>
          </select>
        </div>
        <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={create}>
          Create Workspace
        </button>
      </div>
      {loading && <div className="msg-info">Loading workspaces…</div>}
      {workspaces.length > 0 && (
        <table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
          <thead>
            <tr>
              <th scope="col">ID</th>
              <th scope="col">Name</th>
              <th scope="col">Storage</th>
              <th scope="col">Runtime</th>
              <th scope="col"></th>
            </tr>
          </thead>
          <tbody>
            {workspaces.map((ws) => (
              <tr key={ws.id}>
                <td>
                  <code>{ws.id}</code>
                </td>
                <td>{ws.name}</td>
                <td>
                  <Bdg color="b">{String(ws.storage_mode ?? "")}</Bdg>
                </td>
                <td>
                  <Bdg color="p">{String(ws.runtime_mode ?? "")}</Bdg>
                </td>
                <td className="text-right">
                  <button type="button" className="inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--danger)] border border-[color-mix(in_oklch,var(--danger)_35%,transparent)] transition-colors duration-150 hover:bg-[color-mix(in_oklch,var(--danger)_10%,transparent)] hover:border-[var(--danger)]" onClick={() => setShowDelete(ws.id)}>
                    Delete
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {showDelete && (
        <ConfirmDialog
          title="Delete Workspace"
          message={`Permanently delete workspace "${workspaces.find((w) => w.id === showDelete)?.name ?? showDelete}"? This cannot be undone.`}
          confirmLabel="Delete"
          variant="danger"
          onConfirm={() => {
            remove(showDelete);
            setShowDelete(null);
          }}
          onCancel={() => setShowDelete(null)}
        />
      )}
    </div>
  );
}
