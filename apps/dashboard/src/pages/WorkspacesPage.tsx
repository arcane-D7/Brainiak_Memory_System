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
    <div className="page">
      <PageHead prefix="sys.02" title="Workspaces" />
      {error && <div className="msg-err">{error}</div>}
      <div className="card">
        <div className="card-title">New Workspace</div>
        <div className="fg2" style={{ marginBottom: 10 }}>
          <input
            className="field"
            placeholder="ID — lowercase slug"
            value={form.id}
            onChange={(e) => setForm({ ...form, id: e.target.value })}
          />
          <input
            className="field"
            placeholder="Display name"
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
          />
          <input
            className="field"
            placeholder="Root path"
            value={form.root}
            onChange={(e) => setForm({ ...form, root: e.target.value })}
          />
          <select
            className="field"
            value={form.storage_mode}
            onChange={(e) => setForm({ ...form, storage_mode: e.target.value })}
          >
            <option value="local_only">Local Only</option>
            <option value="local_plus_backup">Local + Backup</option>
            <option value="online_only">Online Only (⚠)</option>
          </select>
        </div>
        <button type="button" className="btn" onClick={create}>
          Create Workspace
        </button>
      </div>
      {loading && <div className="msg-info">Loading workspaces…</div>}
      {workspaces.length > 0 && (
        <table className="tbl">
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
                <td style={{ textAlign: "right" }}>
                  <button type="button" className="btn-danger" onClick={() => setShowDelete(ws.id)}>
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
