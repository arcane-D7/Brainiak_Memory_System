import React, { useState, useEffect } from 'react';
import { ConfirmDialog } from '../molecules/ConfirmDialog';

interface PolicyRule {
  id: string;
  name: string;
  kind: 'Allow' | 'Deny' | 'Ask';
  tool_pattern: string;
  workspace_scope: string;
  priority: number;
  active: boolean;
}

export function PolicyPage() {
  const [policies, setPolicies] = useState<PolicyRule[]>([]);
  const [editing, setEditing] = useState<PolicyRule | null>(null);
  const [showDelete, setShowDelete] = useState<string | null>(null);
  const [testResult, setTestResult] = useState<string | null>(null);

  useEffect(() => {
    fetch('/api/v1/policies').then(r => r.ok && r.json()).then(setPolicies);
  }, []);

  const savePolicy = async (policy: Partial<PolicyRule>) => {
    const method = policy.id ? 'PUT' : 'POST';
    const url = policy.id ? `/api/v1/policies/${policy.id}` : '/api/v1/policies';
    const res = await fetch(url, {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(policy),
    });
    if (res.ok) {
      const saved = await res.json();
      setPolicies(prev => {
        if (policy.id) return prev.map(p => p.id === saved.id ? saved : p);
        return [...prev, saved];
      });
      setEditing(null);
    }
  };

  const deletePolicy = async (id: string) => {
    const res = await fetch(`/api/v1/policies/${id}`, { method: 'DELETE' });
    if (res.ok) setPolicies(prev => prev.filter(p => p.id !== id));
    setShowDelete(null);
  };

  const testPolicy = async (toolName: string) => {
    const res = await fetch('/api/v1/policies/test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ tool_name: toolName, workspace_id: 'all' }),
    });
    if (res.ok) {
      const result = await res.json();
      setTestResult(result.matched_rule || 'No matching rule (default: Allow)');
    }
  };

  return (
    <div className="page">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <h1>Policy Editor</h1>
        <button className="btn" onClick={() => setEditing({
          id: '', name: '', kind: 'Allow', tool_pattern: '*',
          workspace_scope: 'all', priority: 0, active: true
        })}>+ New Policy</button>
      </div>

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

      {editing && (
        <div style={{ position: 'fixed', inset: 0, zIndex: 1000, display: 'flex', alignItems: 'center', justifyContent: 'center', background: 'rgba(0,0,0,0.5)' }}>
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
          <input className="field" placeholder="Tool name (e.g. write_file)" id="test-tool" style={{ flex: 1 }} />
          <button className="btn" onClick={() => { const tool = (document.getElementById('test-tool') as HTMLInputElement).value; if (tool) testPolicy(tool); }}>Test</button>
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
