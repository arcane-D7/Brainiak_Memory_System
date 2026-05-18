import { StrictMode, useState, useEffect, useCallback } from 'react'
import { createRoot } from 'react-dom/client'

const API_BASE = '/api/v1'

// ---------------------------------------------------------------------------
// API key — persisted to localStorage, injected into every authenticated call
// ---------------------------------------------------------------------------

let _apiKey: string = localStorage.getItem('brainiak_api_key') ?? ''

export function setApiKey(key: string): void {
  _apiKey = key
  localStorage.setItem('brainiak_api_key', key)
}

// ---------------------------------------------------------------------------
// API helpers
// ---------------------------------------------------------------------------

async function apiFetch(path: string, opts?: RequestInit) {
  const headers: HeadersInit = {
    'Content-Type': 'application/json',
    ...(_apiKey ? { 'Authorization': `Bearer ${_apiKey}` } : {}),
    ...opts?.headers,
  }
  const res = await fetch(`${API_BASE}${path}`, { ...opts, headers })
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }))
    throw new Error((err as { error?: string }).error ?? res.statusText)
  }
  return res.json()
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------
interface Workspace { id: string; name: string; roots: string[]; storage_mode: string; runtime_mode: string }
interface Provider { id: string; kind: string; base_url: string; default_model?: string }
interface SubagentProfile { id: string; profile: string; provider: string; workspace: string; provider_kind: string }
interface AuditEvent { id?: string; workspace_id: string; event_type: string; detail: string; created_at?: string }

// ---------------------------------------------------------------------------
// Styles (inline for zero-dep)
// ---------------------------------------------------------------------------
const styles = {
  root: { display: 'flex', height: '100vh', fontFamily: 'system-ui, sans-serif', background: '#0f1117', color: '#e5e7eb' },
  sidebar: { width: '220px', background: '#1a1d27', padding: '1rem 0', flexShrink: 0, display: 'flex', flexDirection: 'column' as const },
  brand: { padding: '0 1.2rem 1rem', borderBottom: '1px solid #2d3748', marginBottom: '0.5rem' },
  brandName: { fontSize: '1.1rem', fontWeight: 700, color: '#60a5fa' },
  brandSub: { fontSize: '0.7rem', color: '#6b7280', marginTop: '2px' },
  navBtn: (active: boolean) => ({
    display: 'block', width: '100%', padding: '0.55rem 1.2rem', textAlign: 'left' as const,
    background: active ? '#2563eb22' : 'transparent', border: 'none', color: active ? '#60a5fa' : '#d1d5db',
    cursor: 'pointer', fontSize: '0.85rem', borderLeft: `3px solid ${active ? '#60a5fa' : 'transparent'}`,
  }),
  main: { flex: 1, padding: '1.5rem 2rem', overflow: 'auto' },
  h1: { fontSize: '1.5rem', fontWeight: 700, marginBottom: '1rem', color: '#f9fafb' },
  card: { background: '#1a1d27', borderRadius: '8px', padding: '1.2rem', marginBottom: '1rem', border: '1px solid #2d3748' },
  badge: (color: string) => ({ background: color + '22', color, borderRadius: '4px', padding: '2px 7px', fontSize: '0.75rem', fontWeight: 600 }),
  btn: { padding: '0.4rem 1rem', background: '#2563eb', color: '#fff', border: 'none', borderRadius: '6px', cursor: 'pointer', fontSize: '0.85rem' },
  btnDanger: { padding: '0.4rem 1rem', background: '#dc2626', color: '#fff', border: 'none', borderRadius: '6px', cursor: 'pointer', fontSize: '0.85rem' },
  input: { background: '#0f1117', border: '1px solid #374151', color: '#e5e7eb', borderRadius: '6px', padding: '0.4rem 0.7rem', fontSize: '0.85rem', width: '100%', marginBottom: '0.5rem' },
  table: { width: '100%', borderCollapse: 'collapse' as const, fontSize: '0.85rem' },
  th: { textAlign: 'left' as const, padding: '0.5rem 0.75rem', background: '#111827', color: '#9ca3af', fontWeight: 600, borderBottom: '1px solid #2d3748' },
  td: { padding: '0.5rem 0.75rem', borderBottom: '1px solid #1f2937' },
  error: { color: '#f87171', fontSize: '0.85rem', marginTop: '0.5rem' },
  status: (ok: boolean) => ({ ...styles.badge(ok ? '#34d399' : '#f87171') }),
}

// ---------------------------------------------------------------------------
// Page components
// ---------------------------------------------------------------------------

function OverviewPage() {
  const [health, setHealth] = useState<{ status: string } | null>(null)
  const [wsCount, setWsCount] = useState<number | null>(null)
  useEffect(() => {
    apiFetch('/health').then(setHealth).catch(() => setHealth({ status: 'unreachable' }))
    apiFetch('/workspaces').then((data: unknown) => setWsCount((data as Workspace[]).length)).catch(() => setWsCount(0))
  }, [])
  return (
    <div>
      <h1 style={styles.h1}>Overview</h1>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill,minmax(200px,1fr))', gap: '1rem' }}>
        <div style={styles.card}>
          <div style={{ color: '#9ca3af', fontSize: '0.8rem' }}>API Status</div>
          <div style={{ fontSize: '1.5rem', fontWeight: 700, marginTop: '0.3rem', color: health?.status === 'ok' ? '#34d399' : '#f87171' }}>
            {health?.status ?? '…'}
          </div>
        </div>
        <div style={styles.card}>
          <div style={{ color: '#9ca3af', fontSize: '0.8rem' }}>Workspaces</div>
          <div style={{ fontSize: '1.5rem', fontWeight: 700, marginTop: '0.3rem' }}>{wsCount ?? '…'}</div>
        </div>
      </div>
      <div style={styles.card}>
        <strong>Quick Start</strong>
        <ol style={{ marginTop: '0.5rem', paddingLeft: '1.2rem', lineHeight: 2, color: '#9ca3af', fontSize: '0.85rem' }}>
          <li>Create a workspace in the <em>Workspaces</em> tab</li>
          <li>Register a model provider in <em>Model Providers</em></li>
          <li>Generate a subagent config in <em>Subagents</em></li>
          <li>Rebuild the workspace index via CLI: <code>brainiak index rebuild --workspace &lt;id&gt;</code></li>
          <li>Let your IDE agent use <code>prepare_context_pack</code> via the Brainiak MCP server</li>
        </ol>
      </div>
    </div>
  )
}

function WorkspacesPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })

  const load = useCallback(() => {
    apiFetch('/workspaces').then((data: unknown) => setWorkspaces(data as Workspace[])).catch(e => setError(String(e)))
  }, [])

  useEffect(() => { load() }, [load])

  const create = async () => {
    try {
      await apiFetch('/workspaces', {
        method: 'POST',
        body: JSON.stringify({ id: form.id, name: form.name, roots: [form.root], storage_mode: form.storage_mode, runtime_mode: form.runtime_mode, created_at: new Date().toISOString() }),
      })
      setForm({ id: '', name: '', root: '', storage_mode: 'local_only', runtime_mode: 'external_ide_subagent' })
      load()
    } catch (e) { setError(String(e)) }
  }

  const remove = async (id: string) => {
    try { await apiFetch(`/workspaces/${id}`, { method: 'DELETE' }); load() }
    catch (e) { setError(String(e)) }
  }

  return (
    <div>
      <h1 style={styles.h1}>Workspaces</h1>
      {error && <div style={styles.error}>{error}</div>}
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>Create Workspace</strong>
        <div style={{ marginTop: '0.75rem', display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0.5rem' }}>
          <input style={styles.input} placeholder="ID (slug)" value={form.id} onChange={e => setForm({ ...form, id: e.target.value })} />
          <input style={styles.input} placeholder="Name" value={form.name} onChange={e => setForm({ ...form, name: e.target.value })} />
          <input style={styles.input} placeholder="Root path" value={form.root} onChange={e => setForm({ ...form, root: e.target.value })} />
          <select style={styles.input} value={form.storage_mode} onChange={e => setForm({ ...form, storage_mode: e.target.value })}>
            <option value="local_only">Local Only</option>
            <option value="local_plus_backup">Local + Backup</option>
            <option value="online_only">Online Only (⚠)</option>
          </select>
        </div>
        <button type="button" style={styles.btn} onClick={create}>Create</button>
      </div>
      <table style={styles.table}>
        <thead><tr><th style={styles.th}>ID</th><th style={styles.th}>Name</th><th style={styles.th}>Storage</th><th style={styles.th}>Runtime</th><th style={styles.th}>Actions</th></tr></thead>
        <tbody>
          {workspaces.map(ws => (
            <tr key={ws.id}>
              <td style={styles.td}><code>{ws.id}</code></td>
              <td style={styles.td}>{ws.name}</td>
              <td style={styles.td}><span style={styles.badge('#60a5fa')}>{String(ws.storage_mode ?? '')}</span></td>
              <td style={styles.td}><span style={styles.badge('#a78bfa')}>{String(ws.runtime_mode ?? '')}</span></td>
              <td style={styles.td}><button type="button" style={styles.btnDanger} onClick={() => remove(ws.id)}>Delete</button></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function ProvidersPage() {
  const [providers, setProviders] = useState<Provider[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ id: '', kind: 'open_ai_compatible', base_url: '', api_key_env: '', default_model: '' })
  const [testing, setTesting] = useState<Record<string, string>>({})

  const load = useCallback(() => {
    apiFetch('/providers').then((data: unknown) => setProviders(data as Provider[])).catch(e => setError(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const add = async () => {
    try {
      const body: Record<string, unknown> = {
        id: form.id, kind: form.kind, base_url: form.base_url,
        chat_path: '', models_path: null, supports_tool_calls: true, supports_streaming: false, supports_json_mode: false,
        extra_headers: [], created_at: new Date().toISOString(),
      }
      if (form.api_key_env) body.api_key_secret_ref = `env:${form.api_key_env}`
      if (form.default_model) body.default_model = form.default_model
      await apiFetch('/providers', { method: 'POST', body: JSON.stringify(body) })
        setForm({ id: '', kind: 'open_ai_compatible', base_url: '', api_key_env: '', default_model: '' })
      load()
    } catch (e) { setError(String(e)) }
  }

  const test = async (id: string) => {
    setTesting(t => ({ ...t, [id]: 'testing…' }))
    try {
      const result = await apiFetch(`/providers/${id}/test`, { method: 'POST' })
      setTesting(t => ({ ...t, [id]: result.ok ? '✓ ok' : `✗ ${result.message}` }))
    } catch (e) { setTesting(t => ({ ...t, [id]: `✗ ${e}` })) }
  }

  const remove = async (id: string) => {
    try { await apiFetch(`/providers/${id}`, { method: 'DELETE' }); load() }
    catch (e) { setError(String(e)) }
  }

  return (
    <div>
      <h1 style={styles.h1}>Model Providers</h1>
      {error && <div style={styles.error}>{error}</div>}
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>Add Provider</strong>
        <div style={{ marginTop: '0.75rem', display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0.5rem' }}>
          <input style={styles.input} placeholder="ID" value={form.id} onChange={e => setForm({ ...form, id: e.target.value })} />
          <select style={styles.input} value={form.kind} onChange={e => setForm({ ...form, kind: e.target.value })}>
            <option value="open_ai_compatible">OpenAI Compatible</option>
            <option value="nvidia_nim">NVIDIA NIM</option>
            <option value="open_router">OpenRouter</option>
            <option value="ollama_http">Ollama HTTP</option>
            <option value="vllm">vLLM</option>
            <option value="tgi">TGI</option>
            <option value="custom_http">Custom HTTP</option>
          </select>
          <input style={styles.input} placeholder="Base URL" value={form.base_url} onChange={e => setForm({ ...form, base_url: e.target.value })} />
          <input style={styles.input} placeholder="API key env var (e.g. OPENAI_API_KEY)" value={form.api_key_env} onChange={e => setForm({ ...form, api_key_env: e.target.value })} />
          <input style={styles.input} placeholder="Default model" value={form.default_model} onChange={e => setForm({ ...form, default_model: e.target.value })} />
        </div>
        <button type="button" style={styles.btn} onClick={add}>Add</button>
      </div>
      <table style={styles.table}>
        <thead><tr><th style={styles.th}>ID</th><th style={styles.th}>Kind</th><th style={styles.th}>Base URL</th><th style={styles.th}>Default Model</th><th style={styles.th}>Actions</th></tr></thead>
        <tbody>
          {providers.map(p => (
            <tr key={p.id}>
              <td style={styles.td}><code>{p.id}</code></td>
              <td style={styles.td}><span style={styles.badge('#fbbf24')}>{String(p.kind ?? '')}</span></td>
              <td style={styles.td}><span style={{ fontSize: '0.8rem', color: '#9ca3af' }}>{p.base_url}</span></td>
              <td style={styles.td}>{p.default_model ?? '—'}</td>
              <td style={styles.td}>
                <button type="button" style={{ ...styles.btn, marginRight: '0.5rem' }} onClick={() => test(p.id)}>Test</button>
                {testing[p.id] && <span style={{ fontSize: '0.8rem', color: testing[p.id].startsWith('✓') ? '#34d399' : '#f87171', marginRight: '0.5rem' }}>{testing[p.id]}</span>}
                <button type="button" style={styles.btnDanger} onClick={() => remove(p.id)}>Delete</button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function SubagentsPage() {
  const [agents, setAgents] = useState<SubagentProfile[]>([])
  const [error, setError] = useState('')
  const [form, setForm] = useState({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })

  const load = useCallback(() => {
    apiFetch('/subagents').then((data: unknown) => setAgents(data as SubagentProfile[])).catch(e => setError(String(e)))
  }, [])
  useEffect(() => { load() }, [load])

  const create = async () => {
    try {
      await apiFetch('/subagents', { method: 'POST', body: JSON.stringify(form) })
      setForm({ profile: 'context-librarian', provider: 'copilot', workspace: '', install: false })
      load()
    } catch (e) { setError(String(e)) }
  }

  return (
    <div>
      <h1 style={styles.h1}>Subagents</h1>
      {error && <div style={styles.error}>{error}</div>}
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>Create Subagent Profile</strong>
        <div style={{ marginTop: '0.75rem', display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0.5rem' }}>
          <select style={styles.input} value={form.profile} onChange={e => setForm({ ...form, profile: e.target.value })}>
            <option value="context-librarian">Context Librarian</option>
            <option value="safe-coder">Safe Coder</option>
          </select>
          <select style={styles.input} value={form.provider} onChange={e => setForm({ ...form, provider: e.target.value })}>
            {['copilot', 'claude-code', 'cursor', 'cline', 'opencode', 'codex-cli'].map(p => <option key={p} value={p}>{p}</option>)}
          </select>
          <input style={styles.input} placeholder="Workspace ID" value={form.workspace} onChange={e => setForm({ ...form, workspace: e.target.value })} />
          <label style={{ display: 'flex', alignItems: 'center', gap: '0.5rem', fontSize: '0.85rem' }}>
            <input type="checkbox" checked={form.install} onChange={e => setForm({ ...form, install: e.target.checked })} />
            Install config files now
          </label>
        </div>
        <button type="button" style={styles.btn} onClick={create}>Create</button>
      </div>
      <table style={styles.table}>
        <thead><tr><th style={styles.th}>ID</th><th style={styles.th}>Profile</th><th style={styles.th}>Provider</th><th style={styles.th}>Workspace</th><th style={styles.th}>Kind</th></tr></thead>
        <tbody>
          {agents.map(a => (
            <tr key={a.id}>
              <td style={styles.td}><code style={{ fontSize: '0.75rem' }}>{a.id.slice(0, 8)}…</code></td>
              <td style={styles.td}>{a.profile}</td>
              <td style={styles.td}><span style={styles.badge('#60a5fa')}>{a.provider}</span></td>
              <td style={styles.td}>{a.workspace}</td>
              <td style={styles.td}><span style={styles.badge('#a78bfa')}>{String(a.provider_kind ?? '')}</span></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function AuditPage() {
  const [events, setEvents] = useState<AuditEvent[]>([])
  const [error, setError] = useState('')
  useEffect(() => {
    apiFetch('/audit').then((data: { events: AuditEvent[] }) => setEvents(data.events ?? [])).catch(e => setError(String(e)))
  }, [])
  return (
    <div>
      <h1 style={styles.h1}>Audit Logs</h1>
      {error && <div style={styles.error}>{error}</div>}
      {events.length === 0 ? <div style={{ color: '#6b7280', fontSize: '0.85rem' }}>No audit events found.</div> :
        <table style={styles.table}>
          <thead><tr><th style={styles.th}>Workspace</th><th style={styles.th}>Event</th><th style={styles.th}>Description</th><th style={styles.th}>Time</th></tr></thead>
          <tbody>
            {events.map((e, i) => (
              <tr key={e.id ?? i}>
                <td style={styles.td}><code>{e.workspace_id}</code></td>
                <td style={styles.td}><span style={styles.badge('#fbbf24')}>{e.event_type}</span></td>
                <td style={styles.td}>{e.detail}</td>
                <td style={{ ...styles.td, color: '#6b7280', fontSize: '0.8rem' }}>{e.created_at ?? '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      }
    </div>
  )
}

function BackupPage() {
  const [workspaceId, setWorkspaceId] = useState('')
  const [result, setResult] = useState('')
  const [error, setError] = useState('')
  const [backups, setBackups] = useState<{ id: string; created_at?: string }[]>([])

  const runBackup = async () => {
    setError(''); setResult('')
    try {
      const res = await apiFetch('/backup/run', { method: 'POST', body: JSON.stringify({ workspace_id: workspaceId }) })
      setResult(`Backup created: ${res.backup_id}`)
      listBackups()
    } catch (e) { setError(String(e)) }
  }

  const listBackups = async () => {
    if (!workspaceId) return
    try {
      const res = await apiFetch(`/backup/${workspaceId}/list`) as { backups?: { id: string; created_at?: string }[] }
      setBackups(res.backups ?? [])
    } catch (_) { /* ignore */ }
  }

  const restoreBackup = async (backupId?: string) => {
    setError(''); setResult('')
    try {
      const res = await apiFetch(`/backup/${workspaceId}/restore`, {
        method: 'POST',
        body: JSON.stringify({ backup_id: backupId }),
      })
      setResult(`Restored ${res.bytes} bytes from backup ${res.backup_id}`)
    } catch (e) { setError(String(e)) }
  }

  return (
    <div>
      <h1 style={styles.h1}>Backup</h1>
      {error && <div style={styles.error}>{error}</div>}
      {result && <div style={{ color: '#34d399', fontSize: '0.85rem', marginBottom: '1rem' }}>{result}</div>}
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>Run Backup</strong>
        <div style={{ marginTop: '0.75rem', display: 'flex', gap: '0.5rem', alignItems: 'center' }}>
          <input style={{ ...styles.input, marginBottom: 0, flex: 1 }} placeholder="Workspace ID" value={workspaceId} onChange={e => setWorkspaceId(e.target.value)} />
          <button type="button" style={styles.btn} onClick={runBackup}>Run Backup</button>
          <button type="button" style={{ ...styles.btn, background: '#374151' }} onClick={listBackups}>List</button>
        </div>
      </div>
      {backups.length > 0 && (
        <div style={styles.card}>
          <strong style={{ color: '#9ca3af' }}>Available Backups</strong>
          <table style={{ ...styles.table, marginTop: '0.75rem' }}>
            <thead><tr><th style={styles.th}>Backup ID</th><th style={styles.th}>Created</th><th style={styles.th}>Actions</th></tr></thead>
            <tbody>
              {backups.map(b => (
                <tr key={b.id}>
                  <td style={styles.td}><code style={{ fontSize: '0.75rem' }}>{b.id}</code></td>
                  <td style={{ ...styles.td, color: '#6b7280', fontSize: '0.8rem' }}>{b.created_at ?? '—'}</td>
                  <td style={styles.td}><button type="button" style={styles.btn} onClick={() => restoreBackup(b.id)}>Restore</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>Restore Latest</strong>
        <p style={{ color: '#6b7280', fontSize: '0.85rem', marginTop: '0.5rem' }}>
          Restores the most recent backup for the workspace above, or use the CLI:{' '}
          <code>brainiak backup restore --workspace &lt;id&gt;</code>
        </p>
        <button type="button" style={styles.btn} onClick={() => restoreBackup()} disabled={!workspaceId}>Restore Latest</button>
      </div>
    </div>
  )
}

function SecurityPage() {
  return (
    <div>
      <h1 style={styles.h1}>Security</h1>
      <div style={styles.card}>
        <strong>Policy Levels</strong>
        <table style={{ ...styles.table, marginTop: '0.75rem' }}>
          <thead><tr><th style={styles.th}>Level</th><th style={styles.th}>Default Action</th><th style={styles.th}>Description</th></tr></thead>
          <tbody>
            {[
              ['0', 'Allow', 'Public read-only operations'],
              ['1', 'Allow', 'Workspace read operations'],
              ['2', 'Ask', 'File writes with preview'],
              ['3', 'Allowlist', 'Tool calls require allowlist'],
              ['4', 'Ask / Deny', 'Sensitive data access'],
              ['5', 'Deny', 'Credential / secret file access'],
            ].map(([lvl, action, desc]) => (
              <tr key={lvl}>
                <td style={styles.td}><span style={styles.badge('#a78bfa')}>{lvl}</span></td>
                <td style={styles.td}>{action}</td>
                <td style={{ ...styles.td, color: '#9ca3af' }}>{desc}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div style={styles.card}>
        <strong>Always Protected Paths</strong>
        <ul style={{ marginTop: '0.5rem', paddingLeft: '1.2rem', lineHeight: 1.8, color: '#9ca3af', fontSize: '0.85rem' }}>
          {['.env', '.ssh', '.aws/credentials', 'id_rsa', 'id_ed25519', 'secrets/', '*.pem', '*.key'].map(p => <li key={p}><code>{p}</code></li>)}
        </ul>
      </div>
    </div>
  )
}

function SettingsPage({ onSaved }: { onSaved?: () => void }) {
  const [key, setKey] = useState(_apiKey)
  const [saved, setSaved] = useState(false)

  const save = () => {
    setApiKey(key.trim())
    setSaved(true)
    onSaved?.()
    setTimeout(() => setSaved(false), 2000)
  }

  return (
    <div>
      <h1 style={styles.h1}>Settings</h1>
      <div style={styles.card}>
        <strong style={{ color: '#9ca3af' }}>API Key</strong>
        <p style={{ color: '#6b7280', fontSize: '0.82rem', margin: '0.4rem 0 0.6rem' }}>
          Paste the key printed by <code>brainiak api</code> on startup, or run{' '}
          <code>brainiak api-key</code> to retrieve it.
        </p>
        <div style={{ display: 'flex', gap: '0.5rem', alignItems: 'center' }}>
          <input
            style={{ ...styles.input, marginBottom: 0, flex: 1, fontFamily: 'monospace' }}
            type="password"
            placeholder="paste Bearer token here…"
            value={key}
            onChange={e => setKey(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && save()}
          />
          <button type="button" style={styles.btn} onClick={save}>Save</button>
        </div>
        {saved && <div style={{ color: '#34d399', fontSize: '0.82rem', marginTop: '0.4rem' }}>Saved ✓</div>}
      </div>
      <div style={styles.card}>
        <p style={{ color: '#9ca3af', fontSize: '0.85rem' }}>
          Settings are managed via the CLI: <code>brainiak init</code> / <code>brainiak workspace set-mode</code>
        </p>
        <p style={{ color: '#9ca3af', fontSize: '0.85rem', marginTop: '0.5rem' }}>
          API server: <code>brainiak api --addr 127.0.0.1:7747</code>
        </p>
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Context Pack Explorer
// ---------------------------------------------------------------------------

interface ContextSnippet {
  file: string
  reason: string
  content: string
}

interface ExcludedItem {
  path: string
  reason: string
}

interface ContextPack {
  id: string
  workspace_id: string
  task: string
  intent: string
  confidence: number
  estimated_tokens: number
  files: string[]
  symbols: string[]
  snippets: ContextSnippet[]
  tests_to_run: string[]
  prior_decisions: string[]
  risks: string[]
  excluded: ExcludedItem[]
  themes: string[]
  related_graph_nodes: string[]
  policy_notes: string[]
  provider_constraints: string[]
  redacted: boolean
}

function ContextPackPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [task, setTask] = useState('')
  const [result, setResult] = useState<ContextPack | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces')
      .then((d: unknown) => {
        const ws = d as Workspace[]
        setWorkspaces(ws)
        if (ws.length > 0) setWsId(ws[0].id)
      })
      .catch(() => {})
  }, [])

  const prepare = async () => {
    if (!wsId || !task.trim()) { setError('Select a workspace and enter a task.'); return }
    setLoading(true); setError(''); setResult(null)
    try {
      const r = await apiFetch('/context/prepare', { method: 'POST', body: JSON.stringify({ workspace_id: wsId, task }) })
      setResult(r as ContextPack)
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  const badge = (color: string, text: string) => (
    <span style={styles.badge(color)}>{text}</span>
  )

  const section = (title: string, items: string[], emptyMsg?: string) => {
    if (items.length === 0 && !emptyMsg) return null
    return (
      <div style={{ marginTop: '0.75rem' }}>
        <div style={{ color: '#9ca3af', fontSize: '0.78rem', marginBottom: '0.3rem', textTransform: 'uppercase' as const, letterSpacing: '0.05em' }}>{title}</div>
        {items.length === 0
          ? <div style={{ color: '#4b5563', fontSize: '0.82rem' }}>{emptyMsg}</div>
          : <ul style={{ margin: 0, paddingLeft: '1.2rem' }}>
              {items.map((it, i) => <li key={i} style={{ color: '#d1d5db', fontSize: '0.82rem', marginBottom: '0.15rem' }}>{it}</li>)}
            </ul>
        }
      </div>
    )
  }

  return (
    <div>
      <h1 style={styles.h1}>Context Pack Explorer</h1>
      <div style={styles.card}>
        <div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' as const, alignItems: 'center' }}>
          <select
            style={{ ...styles.input, marginBottom: 0, width: 'auto', minWidth: '160px' }}
            value={wsId}
            onChange={e => setWsId(e.target.value)}
          >
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <input
            style={{ ...styles.input, marginBottom: 0, flex: 1, minWidth: '200px' }}
            placeholder="Describe your coding task…"
            value={task}
            onChange={e => setTask(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && prepare()}
          />
          <button type="button" style={styles.btn} onClick={prepare} disabled={loading}>
            {loading ? 'Loading…' : 'Prepare Pack'}
          </button>
        </div>
        {error && <div style={styles.error}>{error}</div>}
      </div>

      {result && (
        <div style={styles.card}>
          {/* Header row */}
          <div style={{ display: 'flex', gap: '0.75rem', flexWrap: 'wrap' as const, marginBottom: '0.75rem', alignItems: 'center' }}>
            <code style={{ color: '#6b7280', fontSize: '0.75rem' }}>id: {result.id}</code>
            {badge('#60a5fa', `~${result.estimated_tokens} tokens`)}
            {badge('#a78bfa', `confidence ${typeof result.confidence === 'number' ? (result.confidence * 100).toFixed(0) : '?'}%`)}
            {result.redacted && badge('#ef4444', 'redacted')}
          </div>

          {result.intent && (
            <div style={{ marginBottom: '0.75rem', color: '#d1d5db', fontSize: '0.85rem' }}>
              <span style={{ color: '#9ca3af' }}>intent: </span>{result.intent}
            </div>
          )}

          {/* Files */}
          <div style={{ marginTop: '0.5rem' }}>
            <div style={{ color: '#9ca3af', fontSize: '0.78rem', marginBottom: '0.3rem', textTransform: 'uppercase' as const, letterSpacing: '0.05em' }}>
              Files ({result.files.length})
            </div>
            {result.files.length === 0 ? (
              <div style={{ color: '#4b5563', fontSize: '0.82rem' }}>
                No files in index yet. Run <code>brainiak index rebuild --workspace {wsId}</code> first.
              </div>
            ) : (
              result.files.map((f, i) => {
                const snips = result.snippets.filter(s => s.file === f)
                return (
                  <div key={i} style={{ ...styles.card, marginBottom: '0.4rem', borderColor: '#374151' }}>
                    <code style={{ color: '#60a5fa', fontSize: '0.82rem' }}>{f}</code>
                    {snips.length === 0 && (
                      <div style={{ color: '#4b5563', fontSize: '0.78rem', marginTop: '0.2rem' }}>no snippets extracted</div>
                    )}
                    {snips.map((s, j) => (
                      <div key={j} style={{ marginTop: '0.35rem' }}>
                        <div style={{ color: '#9ca3af', fontSize: '0.75rem' }}>{s.reason}</div>
                        <pre style={{ margin: '0.2rem 0 0', fontSize: '0.75rem', color: '#d1d5db', whiteSpace: 'pre-wrap' as const, overflowWrap: 'break-word' as const, background: '#111827', padding: '0.4rem', borderRadius: '4px' }}>{s.content}</pre>
                      </div>
                    ))}
                  </div>
                )
              })
            )}
          </div>

          {section('Tests to run', result.tests_to_run, 'none identified')}
          {section('Prior decisions', result.prior_decisions, 'none recorded')}
          {section('Risks', result.risks, 'none identified')}
          {section('Themes', result.themes)}
          {section('Policy notes', result.policy_notes)}
          {section('Provider constraints', result.provider_constraints)}

          {result.excluded.length > 0 && (
            <div style={{ marginTop: '0.75rem' }}>
              <div style={{ color: '#9ca3af', fontSize: '0.78rem', marginBottom: '0.3rem', textTransform: 'uppercase' as const, letterSpacing: '0.05em' }}>Excluded ({result.excluded.length})</div>
              <ul style={{ margin: 0, paddingLeft: '1.2rem' }}>
                {result.excluded.map((ex, i) => (
                  <li key={i} style={{ color: '#6b7280', fontSize: '0.82rem', marginBottom: '0.15rem' }}>
                    <code style={{ color: '#9ca3af' }}>{ex.path}</code> — {ex.reason}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Memory Browser
// ---------------------------------------------------------------------------

interface MemoryEpisode { id?: string; kind?: string; content: string; created_at?: string; workspace_id?: string; tags?: string[] }

function MemoryBrowserPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [episodes, setEpisodes] = useState<MemoryEpisode[]>([])
  const [query, setQuery] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces')
      .then((d: unknown) => {
        const ws = d as Workspace[]
        setWorkspaces(ws)
        if (ws.length > 0) setWsId(ws[0].id)
      })
      .catch(() => {})
  }, [])

  const search = async () => {
    if (!wsId) { setError('Select a workspace first.'); return }
    setLoading(true); setError('')
    try {
      const r = await apiFetch(`/memory/${wsId}/episodes?q=${encodeURIComponent(query)}`) as { episodes?: MemoryEpisode[] }
      const fetched: MemoryEpisode[] = (r.episodes ?? []).map(ep => ({
        ...ep,
        content: (ep as unknown as { summary?: string; title?: string }).summary
          ?? (ep as unknown as { title?: string }).title
          ?? ep.content
          ?? '',
      }))
      setEpisodes(fetched.length > 0 ? fetched : [{ content: 'No memory episodes found for this workspace yet.', kind: 'info' }])
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  return (
    <div>
      <h1 style={styles.h1}>Memory Browser</h1>
      <div style={styles.card}>
        <div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' as const, alignItems: 'center' }}>
          <select
            style={{ ...styles.input, marginBottom: 0, width: 'auto', minWidth: '160px' }}
            value={wsId}
            onChange={e => setWsId(e.target.value)}
          >
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <input
            style={{ ...styles.input, marginBottom: 0, flex: 1, minWidth: '180px' }}
            placeholder="Search memory (leave empty for all)…"
            value={query}
            onChange={e => setQuery(e.target.value)}
            onKeyDown={e => e.key === 'Enter' && search()}
          />
          <button type="button" style={styles.btn} onClick={search} disabled={loading}>
            {loading ? 'Loading…' : 'Search'}
          </button>
        </div>
        {error && <div style={styles.error}>{error}</div>}
      </div>
      {episodes.length > 0 && (
        <div>
          {episodes.map((ep, i) => (
            <div key={i} style={styles.card}>
              <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: '0.3rem' }}>
                <span style={styles.badge('#34d399')}>{ep.kind ?? 'episode'}</span>
                {ep.created_at && <span style={{ color: '#6b7280', fontSize: '0.78rem' }}>{ep.created_at}</span>}
              </div>
              <pre style={{ margin: 0, fontSize: '0.82rem', color: '#d1d5db', whiteSpace: 'pre-wrap' as const, overflowWrap: 'break-word' as const }}>{ep.content}</pre>
              {ep.tags && ep.tags.length > 0 && (
                <div style={{ marginTop: '0.4rem', display: 'flex', gap: '0.3rem', flexWrap: 'wrap' as const }}>
                  {ep.tags.map(t => <span key={t} style={styles.badge('#60a5fa')}>{t}</span>)}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Graph Visualizer
// ---------------------------------------------------------------------------

interface GraphNode { id: string; label: string; kind: string; path?: string; edge_count?: number }
interface GraphEdge { from: string; to: string; kind: string }
interface GraphData { nodes?: GraphNode[]; edges?: GraphEdge[]; workspace_id?: string }

function GraphPage() {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([])
  const [wsId, setWsId] = useState('')
  const [graph, setGraph] = useState<GraphData | null>(null)
  const [filter, setFilter] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    apiFetch('/workspaces')
      .then((d: unknown) => {
        const ws = d as Workspace[]
        setWorkspaces(ws)
        if (ws.length > 0) setWsId(ws[0].id)
      })
      .catch(() => {})
  }, [])

  const load = async () => {
    if (!wsId) { setError('Select a workspace first.'); return }
    setLoading(true); setError('')
    try {
      const g = await apiFetch(`/graph/${wsId}`) as GraphData
      setGraph(g)
    } catch (e) { setError(String(e)) } finally { setLoading(false) }
  }

  const filtered = graph?.nodes?.filter(n =>
    !filter || n.label.toLowerCase().includes(filter.toLowerCase()) || n.kind.toLowerCase().includes(filter.toLowerCase())
  ) ?? []

  const kindColor: Record<string, string> = { file: '#60a5fa', function: '#34d399', class: '#a78bfa', module: '#fbbf24', type: '#f87171' }

  return (
    <div>
      <h1 style={styles.h1}>Knowledge Graph</h1>
      <div style={styles.card}>
        <div style={{ display: 'flex', gap: '0.5rem', flexWrap: 'wrap' as const, alignItems: 'center' }}>
          <select
            style={{ ...styles.input, marginBottom: 0, width: 'auto', minWidth: '160px' }}
            value={wsId}
            onChange={e => setWsId(e.target.value)}
          >
            {workspaces.map(w => <option key={w.id} value={w.id}>{w.name || w.id}</option>)}
          </select>
          <button type="button" style={styles.btn} onClick={load} disabled={loading}>
            {loading ? 'Loading…' : 'Load Graph'}
          </button>
        </div>
        {error && <div style={styles.error}>{error}</div>}
      </div>
      {graph && (
        <>
          <div style={styles.card}>
            <div style={{ display: 'flex', gap: '1rem', color: '#9ca3af', fontSize: '0.82rem', marginBottom: '0.75rem' }}>
              <span>Nodes: <strong style={{ color: '#e5e7eb' }}>{graph.nodes?.length ?? 0}</strong></span>
              <span>Edges: <strong style={{ color: '#e5e7eb' }}>{graph.edges?.length ?? 0}</strong></span>
            </div>
            <input
              style={{ ...styles.input, marginBottom: '0.75rem' }}
              placeholder="Filter by name or kind…"
              value={filter}
              onChange={e => setFilter(e.target.value)}
            />
            {filtered.length === 0 && (
              <div style={{ color: '#6b7280', fontSize: '0.85rem' }}>
                No nodes yet. Index the workspace with <code>brainiak index rebuild --workspace {wsId}</code>.
              </div>
            )}
            <table style={styles.table}>
              <thead>
                <tr>
                  <th style={styles.th}>Kind</th>
                  <th style={styles.th}>Label</th>
                  <th style={styles.th}>Path</th>
                  <th style={styles.th}>Edges</th>
                </tr>
              </thead>
              <tbody>
                {filtered.slice(0, 200).map((n, i) => (
                  <tr key={n.id || i}>
                    <td style={styles.td}><span style={styles.badge(kindColor[n.kind] ?? '#9ca3af')}>{n.kind}</span></td>
                    <td style={{ ...styles.td, color: '#e5e7eb' }}>{n.label}</td>
                    <td style={{ ...styles.td, color: '#6b7280', fontFamily: 'monospace', fontSize: '0.78rem' }}>{n.path ?? '—'}</td>
                    <td style={styles.td}>{n.edge_count ?? '—'}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {filtered.length > 200 && <div style={{ color: '#6b7280', fontSize: '0.82rem', marginTop: '0.5rem' }}>Showing 200 of {filtered.length} nodes.</div>}
          </div>
          {(graph.edges ?? []).length > 0 && (
            <div style={styles.card}>
              <strong style={{ color: '#9ca3af' }}>Edges (first 100)</strong>
              <table style={{ ...styles.table, marginTop: '0.5rem' }}>
                <thead>
                  <tr>
                    <th style={styles.th}>From</th>
                    <th style={styles.th}>Kind</th>
                    <th style={styles.th}>To</th>
                  </tr>
                </thead>
                <tbody>
                  {(graph.edges ?? []).slice(0, 100).map((e, i) => (
                    <tr key={i}>
                      <td style={{ ...styles.td, fontFamily: 'monospace', fontSize: '0.78rem', color: '#60a5fa' }}>{e.from}</td>
                      <td style={styles.td}><span style={styles.badge('#fbbf24')}>{e.kind}</span></td>
                      <td style={{ ...styles.td, fontFamily: 'monospace', fontSize: '0.78rem', color: '#a78bfa' }}>{e.to}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

const NAV: { label: string; icon: string }[] = [
  { label: 'Overview', icon: '⬡' },
  { label: 'Workspaces', icon: '📁' },
  { label: 'Model Providers', icon: '🔌' },
  { label: 'Subagents', icon: '🤖' },
  { label: 'Context Pack', icon: '📦' },
  { label: 'Memory Browser', icon: '🧠' },
  { label: 'Graph', icon: '🕸' },
  { label: 'Backup', icon: '💾' },
  { label: 'Audit', icon: '📋' },
  { label: 'Security', icon: '🔒' },
  { label: 'Settings', icon: '⚙' },
]

function PageContent({ page, onApiKeySaved }: { page: string; onApiKeySaved: () => void }) {
  switch (page) {
    case 'Overview': return <OverviewPage />
    case 'Workspaces': return <WorkspacesPage />
    case 'Model Providers': return <ProvidersPage />
    case 'Subagents': return <SubagentsPage />
    case 'Context Pack': return <ContextPackPage />
    case 'Memory Browser': return <MemoryBrowserPage />
    case 'Graph': return <GraphPage />
    case 'Backup': return <BackupPage />
    case 'Audit': return <AuditPage />
    case 'Security': return <SecurityPage />
    case 'Settings': return <SettingsPage onSaved={onApiKeySaved} />
    default: return <div style={{ color: '#9ca3af' }}>Page not found</div>
  }
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

function App() {
  const [page, setPage] = useState('Overview')
  // Track whether a key is set so the sidebar badge updates after save
  const [hasKey, setHasKey] = useState(!!_apiKey)

  return (
    <div style={styles.root}>
      <nav style={styles.sidebar}>
        <div style={styles.brand}>
          <div style={styles.brandName}>Brainiak</div>
          <div style={styles.brandSub}>Memory System</div>
        </div>
        {NAV.map(({ label, icon }) => (
          <button type="button" key={label} style={styles.navBtn(page === label)} onClick={() => setPage(label)}>
            {icon} {label}
          </button>
        ))}
        <div style={{ marginTop: 'auto', padding: '0.75rem 1.2rem', borderTop: '1px solid #2d3748' }}>
          <span style={styles.badge(hasKey ? '#34d399' : '#f87171')}>
            {hasKey ? '● API key set' : '● No API key'}
          </span>
          {!hasKey && (
            <div style={{ color: '#9ca3af', fontSize: '0.72rem', marginTop: '0.3rem' }}>
              Configure in Settings ⚙
            </div>
          )}
        </div>
      </nav>
      <main style={styles.main}>
        <PageContent page={page} onApiKeySaved={() => setHasKey(!!_apiKey)} />
      </main>
    </div>
  )
}

const rootEl = document.getElementById('root')
if (!rootEl) throw new Error('Root element #root not found')
createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>
)

