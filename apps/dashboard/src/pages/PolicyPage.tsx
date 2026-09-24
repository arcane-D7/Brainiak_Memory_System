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
    <div className="animate-[fadein_0.22s_ease-out]">
      <PageHead prefix="sys.16" title="Policy Editor" />

      {loading && (
        <div className="msg-info">Loading policies…</div>
      )}

      {error && (
        <div className="text-[var(--danger)] text-[0.8rem] py-1.5 mb-3" >
          {error}
          <button onClick={() => setError("")} aria-label="Dismiss error" className="float-right bg-transparent border-0 text-inherit cursor-pointer font-bold">×</button>
        </div>
      )}

      <div className="flex justify-end mb-3">
        <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={() => setEditing({
          id: '', name: '', kind: 'Allow', tool_pattern: '*',
          workspace_scope: 'all', priority: 0, active: true
        })}>+ New Policy</button>
      </div>

      {!loading && policies.length === 0 && (
        <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] text-center p-[2rem]" >
          <p className="text-[var(--t3)]">No policies defined.</p>
          <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none mt-2" onClick={() => setEditing({
id: '', name: '', kind: 'Allow', tool_pattern: '*',
workspace_scope: 'all', priority: 0, active: true
          })} >+ New Policy</button>
        </div>
      )}

      {policies.length > 0 && (
        <table className="w-full border-collapse text-[0.81rem] [&_th]:px-3 [&_th]:py-2 [&_th]:text-left [&_th]:text-[0.69rem] [&_th]:font-semibold [&_th]:uppercase [&_th]:tracking-[0.09em] [&_th]:whitespace-nowrap [&_th]:text-[var(--t3)] [&_th]:border-b [&_th]:border-border [&_td]:px-3 [&_td]:py-[9px] [&_td]:border-b [&_td]:border-border [&_td]:text-[var(--t2)] [&_td:first-child]:text-[var(--t1)] [&_tbody_tr:hover_td]:bg-[var(--surface-hi)] [&_tbody_tr:last-child_td]:border-b-0">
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
                <td><span className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[0.69rem] font-semibold tracking-[0.03em] whitespace-nowrap bdg-${p.kind === 'Allow' ? 'g' : p.kind === 'Deny' ? 'r' : 'y'}`}>{p.kind}</span></td>
                <td className="font-mono text-[0.8rem]">{p.tool_pattern}</td>
                <td>{p.workspace_scope}</td>
                <td>{p.active ? '✅' : '❌'}</td>
                <td>
                  <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed btn-sm" onClick={() => setEditing(p)}>Edit</button>
                  <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed btn-sm text-destructive" onClick={() => setShowDelete(p.id)}>Delete</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {editing && (
        <div ref={editRef} role="dialog" aria-modal="true" aria-label={editing.id ? 'Edit Policy' : 'New Policy'} onKeyDown={(e) => { if (e.key === "Escape") setEditing(null); }}className="fixed inset-0 z-[1000] flex items-center justify-center bg-[oklch(0% 0 / 0.65)]">
          <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] max-w-[500px] w-[90%] p-[1.5rem]" >
            <h3>{editing.id ? 'Edit Policy' : 'New Policy'}</h3>
            <div className="flex items-center gap-3"><label className="w-28 shrink-0 text-sm text-[var(--t2)]">Name</label><input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" value={editing.name} onChange={e => setEditing({...editing, name: e.target.value})} /></div>
            <div className="flex items-center gap-3">
              <label>Decision</label>
              <select className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" value={editing.kind} onChange={e => setEditing({...editing, kind: e.target.value as any})}>
                <option value="Allow">Allow</option><option value="Deny">Deny</option><option value="Ask">Ask (require approval)</option>
              </select>
            </div>
            <div className="flex items-center gap-3"><label className="w-28 shrink-0 text-sm text-[var(--t2)]">Tool Pattern</label><input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" value={editing.tool_pattern} onChange={e => setEditing({...editing, tool_pattern: e.target.value})} placeholder="e.g. file_*" /></div>
            <div className="flex items-center gap-3">
              <label>Workspace</label>
              <select className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" value={editing.workspace_scope} onChange={e => setEditing({...editing, workspace_scope: e.target.value})}>
                <option value="all">All Workspaces</option>
              </select>
            </div>
            <div className="flex items-center gap-3"><label className="w-28 shrink-0 text-sm text-[var(--t2)]">Priority</label><input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)]" type="number" value={editing.priority} onChange={e => setEditing({...editing, priority: parseInt(e.target.value) || 0})} /></div>
            <div className="flex items-center gap-3"><label className="w-28 shrink-0 text-sm text-[var(--t2)]">Active</label><input type="checkbox" checked={editing.active} onChange={event => setEditing(prev => prev ? {...prev, active: event.target.checked} : prev)} /></div>
            <div className="flex gap-[0.5rem] justify-end mt-[1rem]">
              <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none inline-flex items-center gap-[5px] rounded-[5px] px-[13px] py-[5px] text-[0.75rem] font-medium uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-transparent text-[var(--t2)] border border-border transition-colors duration-150 hover:border-[var(--accent-dim)] hover:text-[var(--t1)] hover:bg-[var(--surface-hi)] disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed" onClick={() => setEditing(null)}>Cancel</button>
              <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={() => savePolicy(editing)}>Save</button>
            </div>
          </div>
        </div>
      )}

      <div className="rounded-[10px] border border-border bg-[color-mix(in_oklch,var(--surface)_92%,transparent)] px-5 py-[18px] mb-3 shadow-[0_1px_2px_oklch(0%_0_0/0.18),0_4px_14px_oklch(0%_0_0/0.12)] backdrop-blur-[6px] transition-colors duration-150 hover:border-[var(--border-hi)] mt-[1rem]" >
        <h3>Test Policy</h3>
        <div className="flex gap-[0.5rem] items-center">
          <input className="block w-full px-[11px] py-2 bg-background border border-border rounded-md text-[0.82rem] text-[var(--t1)] outline-none transition-[border-color,box-shadow] duration-150 focus:border-[var(--accent-dim)] focus:shadow-[0_0_0_3px_var(--accent-lo)] placeholder:text-[var(--t3)] flex-1" placeholder="Tool name (e.g. write_file)" value={testToolName} onChange={e => setTestToolName(e.target.value)} />
          <button className="inline-flex items-center gap-[5px] rounded-[5px] px-3.5 py-1.5 text-[0.75rem] font-bold uppercase tracking-[0.06em] whitespace-nowrap cursor-pointer bg-[var(--accent)] text-[var(--bg)] transition-colors duration-150 hover:bg-gold hover:-translate-y-px active:translate-y-0 disabled:pointer-events-none disabled:opacity-35 disabled:cursor-not-allowed disabled:transform-none" onClick={() => { if (testToolName) testPolicy(testToolName); }}>Test</button>
        </div>
        {testResult && <p className="mt-[0.5rem] text-sm">Result: {testResult}</p>}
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
