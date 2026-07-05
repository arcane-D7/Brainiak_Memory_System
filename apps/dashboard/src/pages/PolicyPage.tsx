import React, { useState, useEffect, useRef } from 'react';
import { ConfirmDialog } from '../molecules/ConfirmDialog';
import { PageHead } from '../atoms/PageHead';
import { useFocusTrap } from '../hooks/useFocusTrap';
import { api, type PolicyRule } from '../api';

export function PolicyPage() {
  const [policies, setPolicies] = useState<PolicyRule[]>([]);
  const [editing, setEditing] = useState<PolicyRule | null>(null);
  const [showDelete, setShowDelete] = useState<string | null>(null);
  const [testResult, setTestResult] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [testToolName, setTestToolName] = useState("");
  const editRef = useRef<HTMLDivElement>(null);
  useFocusTrap(editRef, editing !== null);

  useEffect(() => {
    setLoading(true);
    api.policies.list()
      .then((data) => setPolicies(data.policies ?? []))
      .catch(() => setPolicies([]))
      .finally(() => setLoading(false));
  }, []);

  const savePolicy = async (policy: Partial<PolicyRule>) => {
    setError("");
    try {
      if (policy.id) {
        const saved = await api.policies.update(policy.id, policy) as PolicyRule;
        setPolicies(prev => prev.map(p => p.id === saved.id ? saved : p));
      } else {
        const saved = await api.policies.create(policy) as PolicyRule;
        setPolicies(prev => [...prev, saved]);
      }
      setEditing(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const deletePolicy = async (id: string) => {
    setError("");
    try {
      await api.policies.delete(id);
      setPolicies(prev => prev.filter(p => p.id !== id));
    } catch (e) {
      setError(String(e));
    }
    setShowDelete(null);
  };

  const testPolicy = async (toolName: string) => {
    setError("");
    try {
      const result = await api.policies.test(toolName, 'all');
      setTestResult(result.matched_rule || 'No matching rule (default: Allow)');
    } catch (e) {
      setTestResult(String(e));
    }
  };

  return (
    <div className="page">
      <PageHead prefix="sys.16" title="Policy Editor" />

      {loading && (
        <div className="msg-info">Loading policies…</div>
      )}

      {error && (
        <div className="msg-err" style={{ marginBottom: 12 }}>
          {error}
          <button onClick={() => setError("")} aria-label="Dismiss error" style={{ float: "right", background: "none", border: "none", color: "inherit", cursor: "pointer", fontWeight: 700 }}>×</button>
        </div>
      )}

      <div style={{ display: 'flex', justifyContent: 'flex-end', marginBottom: 12 }}>
        <button className="btn" onClick={() => setEditing({
          id: '', name: '', kind: 'Allow', tool_pattern: '*',
          workspace_scope: 'all', priority: 0, active: true
        })}>+ New Policy</button>
      </div>

      {!loading && policies.length === 0 && (
        <div className="card" style={{ textAlign: "center", padding: "2rem" }}>
          <p style={{ color: "var(--t3)" }}>No policies defined.</p>
          <button className="btn" onClick={() => setEditing({
            id: '', name: '', kind: 'Allow', tool_pattern: '*',
            workspace_scope: 'all', priority: 0, active: true
          })} style={{ marginTop: 8 }}>+ New Policy</button>
        </div>
      )}

      {policies.length > 0 && (
        <table className="tbl">
          <thead>
            <tr>
              <th scope="col">Priority</th><th scope="col">Name</th><th scope="col">Kind</th>
              <th scope="col">Tool Pattern</th><th scope="col">Scope</th><th scope="col">Active</th><th scope="col">Actions</th>
            </tr>
          </thead>
          <tbody>
            {[...policies].sort((a, b) => b.priority - a.priority).map(p => (
              <tr key={p.id}>
                <td>{p.priority}</td>
                <td>{p.name}</td>
                <td><span className={`bdg bdg-${p.kind === 'Allow' ? 'g' : p.kind === 'Deny' ? 'r' : 'y'}`}>{p.kind}</span></td>
                <td style={{ fontFamily: 'monospace', fontSize: '0.8rem' }}>{p.tool_pattern}</td>
                <td>{p.workspace_scope}</td>
                <td>{p.active ? '✅' : '❌'}</td>
                <td>
                  <button className="btn btn-ghost btn-sm" onClick={() => setEditing(p)}>Edit</button>
                  <button className="btn btn-ghost btn-sm" style={{ color: 'var(--danger)' }} onClick={() => setShowDelete(p.id)}>Delete</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {editing && (
        <div ref={editRef} role="dialog" aria-modal="true" aria-label={editing.id ? 'Edit Policy' : 'New Policy'} style={{ position: 'fixed', inset: 0, zIndex: 1000, display: 'flex', alignItems: 'center', justifyContent: 'center', background: 'oklch(0% 0 0 / 0.65)' }}
          onKeyDown={(e) => { if (e.key === "Escape") setEditing(null); }}>
          <div className="card" style={{ maxWidth: 500, width: '90%', padding: '1.5rem' }}>
            <h3>{editing.id ? 'Edit Policy' : 'New Policy'}</h3>
            <div className="field-row"><label>Name</label><input className="field" value={editing.name} onChange={e => setEditing({...editing, name: e.target.value})} /></div>
            <div className="field-row">
              <label>Decision</label>
              <select className="field" value={editing.kind} onChange={e => setEditing({...editing, kind: e.target.value as any})}>
                <option value="Allow">Allow</option><option value="Deny">Deny</option><option value="Ask">Ask (require approval)</option>
              </select>
            </div>
            <div className="field-row"><label>Tool Pattern</label><input className="field" value={editing.tool_pattern} onChange={e => setEditing({...editing, tool_pattern: e.target.value})} placeholder="e.g. file_*" /></div>
            <div className="field-row">
              <label>Workspace</label>
              <select className="field" value={editing.workspace_scope} onChange={e => setEditing({...editing, workspace_scope: e.target.value})}>
                <option value="all">All Workspaces</option>
              </select>
            </div>
            <div className="field-row"><label>Priority</label><input className="field" type="number" value={editing.priority} onChange={e => setEditing({...editing, priority: parseInt(e.target.value) || 0})} /></div>
            <div className="field-row"><label>Active</label><input type="checkbox" checked={editing.active} onChange={e => setEditing({...editing, active: e.target.checked})} /></div>
            <div style={{ display: 'flex', gap: '0.5rem', justifyContent: 'flex-end', marginTop: '1rem' }}>
              <button className="btn btn-ghost" onClick={() => setEditing(null)}>Cancel</button>
              <button className="btn" onClick={() => savePolicy(editing)}>Save</button>
            </div>
          </div>
        </div>
      )}

      <div className="card" style={{ marginTop: '1rem' }}>
        <h3>Test Policy</h3>
        <div style={{ display: 'flex', gap: '0.5rem', alignItems: 'center' }}>
          <input className="field" placeholder="Tool name (e.g. write_file)" value={testToolName} onChange={e => setTestToolName(e.target.value)} style={{ flex: 1 }} />
          <button className="btn" onClick={() => { if (testToolName) testPolicy(testToolName); }}>Test</button>
        </div>
        {testResult && <p style={{ marginTop: '0.5rem', fontSize: '0.85rem' }}>Result: {testResult}</p>}
      </div>

      {showDelete && (
        <ConfirmDialog title="Delete Policy" message="This will permanently remove this policy rule."
          confirmLabel="Delete" variant="danger"
          onConfirm={() => deletePolicy(showDelete)} onCancel={() => setShowDelete(null)} />
      )}
    </div>
  );
}

export default PolicyPage;
